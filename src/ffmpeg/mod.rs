pub(crate) mod compress;
pub(crate) mod manager;
mod plan;
mod social;
mod system;
mod tone;

use crate::{
    error::{Code, FliqError, Result},
    formats::Format,
    notify::MediaProgress,
    output::write_media,
};
use plan::Decode;
use std::{
    io::{BufRead, BufReader, Read, Seek},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

fn hidden(path: &Path) -> Command {
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
    let mut cmd = Command::new(path);
    cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
        .stdin(Stdio::null());
    cmd
}

fn encoders(pack: &manager::Pack) -> Result<&'static str> {
    static CACHE: OnceLock<std::result::Result<String, String>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            if let Some(listing) = &pack.encoders {
                return Ok(listing.clone());
            }
            let result = pack
                .command("ffmpeg.exe")
                .args(["-hide_banner", "-encoders"])
                .output()
                .map_err(|e| e.to_string())?;
            if !result.status.success() {
                return Err("Cannot list FFmpeg encoders".into());
            }
            Ok(String::from_utf8_lossy(&result.stdout).into_owned())
        })
        .as_deref()
        .map_err(|e| FliqError::media(Code::ToolStart, e))
}

// Sample resident memory, not the driver's virtual address reservation.
// Leave headroom below 600 decimal MB for polling latency and other work.
fn memory_pressure(child: &std::process::Child) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::GetCurrentProcess,
        },
    };
    fn rss(handle: HANDLE) -> usize {
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        let size = size_of_val(&counters) as u32;
        // SAFETY: handles are live for this call, counters has the specified size.
        unsafe { GetProcessMemoryInfo(handle, &mut counters, size) }
            .map_or(0, |_| counters.WorkingSetSize)
    }
    // SAFETY: GetCurrentProcess returns a pseudo handle, requiring no close.
    let parent = rss(unsafe { GetCurrentProcess() });
    parent.saturating_add(rss(HANDLE(child.as_raw_handle()))) >= 520_000_000
}

fn read_percent(line: &str, seconds: f64) -> Option<usize> {
    if seconds <= 0.0 || !seconds.is_finite() {
        return None;
    }
    let us = line.strip_prefix("out_time_us=")?.parse::<u64>().ok()?;
    Some(((us as f64 / (seconds * 10000.0)) as usize).min(99))
}

// Drain progress independently. A stalled encoder may produce no lines at
// all, so cancellation must never block on the stdout reader.
// A later unsupported encoder must not hide a memory stop on an earlier attempt.
fn remember_failure(last: &mut FliqError, error: FliqError) -> Result<()> {
    match error {
        // Another encoder cannot help when the disk is full.
        error if error.code() == Code::DiskFull => Err(error),
        FliqError::Media(_) | FliqError::MediaMemoryLimit => {
            if !matches!(last, FliqError::MediaMemoryLimit) {
                *last = error;
            }
            Ok(())
        }
        other => Err(other),
    }
}

/// FFmpeg reports file and input problems only as text.
fn failure_code(detail: &str, other: Code) -> Code {
    let has = |text| detail.contains(text);
    if has("No space left on device") {
        Code::DiskFull
    } else if has("Permission denied") {
        Code::AccessDenied
    } else if has("Invalid data found when processing input") || has("moov atom not found") {
        Code::MediaUnreadable
    } else {
        other
    }
}

fn execute(cmd: &mut Command, duration: f64, cancelled: impl FnMut(usize) -> bool) -> Result<()> {
    execute_monitored(cmd, duration, cancelled, memory_pressure)
}

fn execute_monitored(
    cmd: &mut Command,
    duration: f64,
    mut cancelled: impl FnMut(usize) -> bool,
    pressure: impl Fn(&std::process::Child) -> bool,
) -> Result<()> {
    let mut errors = tempfile::tempfile()?;
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(errors.try_clone()?)
        .spawn()
        .map_err(|e| FliqError::Start("FFmpeg", e))?;
    let percent = AtomicUsize::new(0);
    let status = thread::scope(|scope| -> Result<_> {
        if let Some(stdout) = child.stdout.take() {
            let current = &percent;
            scope.spawn(move || {
                for line in BufReader::new(stdout)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if let Some(value) = read_percent(&line, duration) {
                        current.store(value, Ordering::Relaxed);
                    }
                }
            });
        }
        loop {
            if cancelled(percent.load(Ordering::Relaxed)) {
                let _ = child.kill();
                child.wait()?;
                return Err(FliqError::Cancelled);
            }
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            if pressure(&child) {
                let _ = child.kill();
                child.wait()?;
                return Err(FliqError::MediaMemoryLimit);
            }
            thread::sleep(Duration::from_millis(10));
        }
    })?;
    if !status.success() {
        errors.rewind()?;
        let mut detail = Vec::new();
        errors.take(2048).read_to_end(&mut detail)?;
        let detail = String::from_utf8_lossy(&detail);
        return Err(FliqError::media(
            failure_code(&detail, Code::MediaFailed),
            format!("FFmpeg exited with {status}: {}", detail.trim()),
        ));
    }
    Ok(())
}

fn capture(mut pipe: impl Read, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    pipe.by_ref().take(limit).read_to_end(&mut bytes)?;
    // Keep draining after the limit so the child can finish writing.
    std::io::copy(&mut pipe, &mut std::io::sink())?;
    Ok(bytes)
}

fn run_probe(cmd: &mut Command, timeout: Duration) -> Result<Output> {
    const LIMIT: u64 = 1024 * 1024;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| FliqError::Start("ffprobe", e))?;
    let deadline = Instant::now() + timeout;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    thread::scope(|scope| {
        let stdout = scope.spawn(move || capture(out, LIMIT + 1));
        let stderr = scope.spawn(move || capture(err, 2048));
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                result => {
                    let _ = child.kill();
                    child.wait()?;
                    result?;
                    return Err(FliqError::media(Code::MediaUnreadable, "ffprobe timed out"));
                }
            }
        };
        let stdout = stdout.join().unwrap()?;
        let stderr = stderr.join().unwrap()?;
        if stdout.len() > LIMIT as usize {
            return Err(FliqError::media(
                Code::MediaUnreadable,
                "ffprobe output too large",
            ));
        }
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    })
}

fn probe_input(pack: &manager::Pack, absolute: &Path) -> Result<plan::Probe> {
    let probe = run_probe(pack
        .command("ffprobe.exe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,width,height,duration,pix_fmt,field_order,avg_frame_rate,color_space,color_transfer:stream_disposition=attached_pic:stream_side_data=side_data_type:format=duration",
            "-of",
            "json",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(absolute), Duration::from_secs(60))?;
    if !probe.status.success() {
        let detail = String::from_utf8_lossy(&probe.stderr);
        return Err(FliqError::media(
            failure_code(&detail, Code::MediaUnreadable),
            format!("ffprobe: {}", detail.trim()),
        ));
    }
    plan::probe(&probe.stdout)
}

// Decoder options must precede the input. Output thread options belong
// after the last input, including the separate GIF palette.
fn media_command(
    pack: &manager::Pack,
    input: &Path,
    threads: &str,
    decoder_threads: &str,
    hwaccel: &[&str],
) -> Command {
    let mut cmd = pack.command("ffmpeg.exe");
    cmd.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostats",
        "-progress",
        "pipe:1",
        "-y",
        "-filter_threads",
        threads,
        "-filter_complex_threads",
        threads,
        "-threads",
        decoder_threads,
        "-protocol_whitelist",
        "file",
    ])
    .args(hwaccel)
    .arg("-i")
    .arg(input);
    cmd
}

// The extra frames cover those NVENC holds. A reported decoding error ends the
// attempt and the software decoder takes over. Both decoders conceal damage that
// goes unreported, but not with the same pixels.
const CUDA_DECODE: [&str; 7] = [
    "-xerror",
    "-hwaccel",
    "cuda",
    "-hwaccel_output_format",
    "cuda",
    "-extra_hw_frames",
    "4",
];

// Frames that NVDEC would hand to NVENC exactly as the software decoder does.
fn decodes_on_gpu(pack: &manager::Pack, input: &Path, info: &plan::Probe) -> bool {
    info.gpu_decodable
        && info.pixels >= plan::MIN_GPU_DECODE_PIXELS
        && has_nvidia_decoder()
        && starts_at_first_pixel(pack, input, info.video_codec.as_deref())
}

// Installed with the NVIDIA driver. Skip an attempt that cannot succeed.
fn has_nvidia_decoder() -> bool {
    std::env::var_os("SystemRoot")
        .is_some_and(|root| Path::new(&root).join("System32/nvcuvid.dll").is_file())
}

// H.264 and HEVC streams can hide pixels at the left or top edge. NVDEC output
// keeps them visible, and only a decoded frame reveals such an offset. VP9 and
// AV1 have no equivalent.
fn starts_at_first_pixel(pack: &manager::Pack, input: &Path, codec: Option<&str>) -> bool {
    if matches!(codec, Some("vp9" | "av1")) {
        return true;
    }
    run_probe(
        pack.command("ffprobe.exe")
            .args([
                "-v",
                "error",
                "-threads",
                "1",
                "-apply_cropping",
                "0",
                "-select_streams",
                "V:0",
                "-read_intervals",
                "%+#1",
                "-show_entries",
                "frame=crop_left,crop_top",
                "-of",
                "default=noprint_wrappers=1",
                "-protocol_whitelist",
                "file",
                "-i",
            ])
            .arg(input),
        Duration::from_secs(20),
    )
    .is_ok_and(|probe| probe.status.success() && has_no_offset(&probe.stdout))
}

// Missing values count as an offset, so an unreadable frame is decoded in software.
fn has_no_offset(probe: &[u8]) -> bool {
    let text = String::from_utf8_lossy(probe);
    ["crop_left=", "crop_top="].iter().all(|key| {
        let mut values = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix(key))
            .peekable();
        values.peek().is_some() && values.all(|value| value == "0")
    })
}

// The pinned Windows pack rejects larger frames in OpenH264. Keep trying
// hardware encoders first, and never silently resize the user's video.
fn check_frame_size(encoder: &str, pixels: u64) -> Result<()> {
    if encoder == "libopenh264" && pixels > 9_437_184 {
        return Err(FliqError::media(
            Code::FrameTooLarge,
            "No usable H.264 encoder for this resolution. OpenH264 supports at most 9,437,184 pixels per frame. Try a smaller source or a compatible hardware encoder.",
        ));
    }
    Ok(())
}

pub(crate) fn convert(
    input: &Path,
    to: Format,
    notifications: Option<bool>,
    opts: &crate::convert::image::ImageOptions,
) -> Result<(PathBuf, bool)> {
    let threads = crate::resources::media_threads(opts);
    let pack = manager::get(notifications.is_some())?;
    let absolute = std::path::absolute(input)?;
    let info = probe_input(pack, &absolute)?;
    let mut plans = plan::plans(&info, to, encoders(pack)?)?;
    if plans.iter().any(|p| p.decode == Decode::Cuda) && !decodes_on_gpu(pack, &absolute, &info) {
        plans.retain(|p| p.decode != Decode::Cuda);
    }
    let mut progress = MediaProgress::new(
        &input.file_name().unwrap_or_default().to_string_lossy(),
        notifications == Some(true),
    );
    let command = |decode| {
        let decoder = if decode == Decode::Parallel {
            crate::resources::decoder_threads(opts, info.video_codec.as_deref())
        } else {
            "1".to_owned()
        };
        let hwaccel: &[&str] = if decode == Decode::Cuda {
            &CUDA_DECODE
        } else {
            &[]
        };
        media_command(pack, &absolute, &threads, &decoder, hwaccel)
    };
    // Build the palette separately so a long clip never has to buffer all
    // frames while waiting for palettegen to flush at the end of the video.
    let palette = if to == Format::Gif {
        let palette = tempfile::Builder::new().suffix(".png").tempfile()?;
        execute(
            command(Decode::Single)
                .args(["-threads", &threads])
                .args([
                    "-map",
                    "0:V:0",
                    "-vf",
                    &format!("{},palettegen", plan::GIF_FILTER),
                    "-frames:v",
                    "1",
                    "-update",
                    "1",
                ])
                .arg(palette.path()),
            info.duration,
            |percent| {
                progress.update(percent / 2);
                progress.cancelled()
            },
        )?;
        Some(palette)
    } else {
        None
    };
    let mut last = FliqError::UnsupportedFormat;
    for plan in plans {
        if let Some(codec) = plan.args.windows(2).find(|pair| pair[0] == "-c:v") {
            if let Err(err) = check_frame_size(&codec[1], info.pixels) {
                remember_failure(&mut last, err)?;
                continue;
            }
        }
        let mut cmd = command(plan.decode);
        if let Some(palette) = &palette {
            cmd.arg("-i").arg(palette.path());
        }
        if !plan.remux {
            cmd.args(["-threads", &threads]);
        }
        cmd.args(&plan.args);
        let output = write_media(input, to, |temp| {
            execute(cmd.arg(temp), info.duration, |percent| {
                progress.update(if palette.is_some() {
                    50 + percent / 2
                } else {
                    percent
                });
                progress.cancelled()
            })?;
            if progress.cancelled() {
                return Err(FliqError::Cancelled);
            }
            Ok(())
        });
        match output {
            Ok(path) => {
                progress.update(100);
                return Ok((path, plan.remux));
            }
            Err(err) => remember_failure(&mut last, err)?,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_drains_both_pipes_and_bounds_diagnostics() {
        if std::env::var_os("FLIQ_PROBE_OUTPUT").is_some() {
            use std::io::Write;
            let block = [b'x'; 256 * 1024];
            std::io::stderr().write_all(&block).unwrap();
            std::io::stdout().write_all(&block).unwrap();
            return;
        }
        let mut cmd = hidden(&std::env::current_exe().unwrap());
        cmd.arg("probe_drains_both_pipes_and_bounds_diagnostics")
            .env("FLIQ_PROBE_OUTPUT", "1");
        let result = run_probe(&mut cmd, Duration::from_secs(5)).unwrap();
        assert!(result.status.success());
        assert!(result.stdout.len() >= 256 * 1024);
        assert_eq!(result.stderr.len(), 2048);
    }

    #[test]
    fn probe_deadline_stops_a_sleeping_child() {
        if std::env::var_os("FLIQ_PROBE_SLEEP").is_some() {
            thread::sleep(Duration::from_secs(30));
            return;
        }
        let mut cmd = hidden(&std::env::current_exe().unwrap());
        cmd.arg("probe_deadline_stops_a_sleeping_child")
            .env("FLIQ_PROBE_SLEEP", "1");
        let start = Instant::now();
        let error = run_probe(&mut cmd, Duration::from_millis(250)).unwrap_err();
        assert_eq!(error.code(), Code::MediaUnreadable);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn oversized_frames_only_rule_out_the_pinned_software_encoder() {
        assert!(check_frame_size("libopenh264", 4096 * 2304).is_ok());
        assert!(check_frame_size("libopenh264", 4096 * 2304 + 1).is_err());
        assert!(check_frame_size("h264_nvenc", 7680 * 4320).is_ok());
        assert!(check_frame_size("copy", 7680 * 4320).is_ok());
    }

    #[test]
    fn ffmpeg_text_selects_a_specific_code() {
        for (text, code) in [
            ("out.mp4: No space left on device", Code::DiskFull),
            ("moov atom not found", Code::MediaUnreadable),
            ("Conversion failed!", Code::MediaFailed),
        ] {
            assert_eq!(failure_code(text, Code::MediaFailed), code);
        }
    }

    #[test]
    fn parses_progress() {
        assert_eq!(read_percent("out_time_us=250000", 1.0), Some(25));
        assert_eq!(read_percent("out_time_us=N/A", 1.0), None);
        assert_eq!(read_percent("out_time_us=5", 0.0), None);
    }
    #[test]
    fn only_a_readable_frame_without_offset_stays_on_the_gpu() {
        assert!(has_no_offset(b"crop_left=0\r\ncrop_top=0\r\n"));
        for probe in [
            "",
            "crop_left=0\n",
            "crop_left=16\ncrop_top=0\n",
            "crop_left=0\ncrop_top=8\n",
            "crop_left=N/A\ncrop_top=N/A\n",
        ] {
            assert!(!has_no_offset(probe.as_bytes()), "{probe}");
        }
    }

    #[test]
    #[ignore = "requires the pinned video pack installed under LOCALAPPDATA"]
    fn hidden_edges_are_detected_in_the_video_stream() {
        let pack = manager::get(false).unwrap();
        let dir = tempfile::tempdir().unwrap();
        for (crop, expected) in [
            ("crop_left=0:crop_top=0", true),
            ("crop_left=0:crop_top=0:crop_right=16", true),
            ("crop_left=16", false),
            ("crop_top=16", false),
        ] {
            let output = dir.path().join("cropped.mkv");
            let status = pack
                .command("ffmpeg.exe")
                .args(["-v", "error", "-y", "-i"])
                .arg(std::path::absolute("tests/fixtures/clip.mkv").unwrap())
                .args(["-map", "0:V:0", "-c", "copy", "-bsf:v"])
                .arg(format!("h264_metadata={crop}"))
                .arg(&output)
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(
                starts_at_first_pixel(pack, &output, Some("h264")),
                expected,
                "{crop}"
            );
        }
    }

    #[test]
    #[ignore = "requires the pinned video pack installed under LOCALAPPDATA"]
    fn cancel_running_ffmpeg_after_progress() {
        let pack = manager::get(false).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("movie.mkv");
        std::fs::copy("tests/fixtures/clip.mkv", &input).unwrap();
        let result = write_media(&input, Format::Mp4, |temp| {
            let mut cmd = pack.command("ffmpeg.exe");
            cmd.args([
                "-nostdin",
                "-hide_banner",
                "-loglevel",
                "error",
                "-progress",
                "pipe:1",
                "-y",
                "-re",
                "-stream_loop",
                "10",
                "-i",
            ])
            .arg(&input)
            .args(["-c", "copy", "-f", "mp4"])
            .arg(temp);
            execute(&mut cmd, 6.0, |percent| {
                percent > 0 && temp.metadata().is_ok_and(|m| m.len() > 0)
            })
        });
        assert!(matches!(result, Err(FliqError::Cancelled)), "{result:?}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn cancel_helper() {
        if let Some(path) = std::env::var_os("FLIQ_PARTIAL_TEST_FILE") {
            std::fs::write(path, b"partial media").unwrap();
            thread::sleep(Duration::from_secs(10));
        }
    }
    #[test]
    fn memory_stop_cleans_up_and_survives_encoder_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("movie.mkv");
        std::fs::write(&input, b"original").unwrap();
        let error = write_media(&input, Format::Mp4, |temp| {
            let mut cmd = hidden(&std::env::current_exe()?);
            cmd.args(["--exact", "ffmpeg::tests::cancel_helper"])
                .env("FLIQ_PARTIAL_TEST_FILE", temp);
            execute_monitored(
                &mut cmd,
                10.0,
                |_| false,
                |_| temp.metadata().is_ok_and(|m| m.len() > 0),
            )
        })
        .unwrap_err();
        let mut last = FliqError::UnsupportedFormat;
        remember_failure(&mut last, error).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let unsupported = check_frame_size("libopenh264", 7680 * 4320).unwrap_err();
        remember_failure(&mut last, unsupported).unwrap();
        assert!(matches!(last, FliqError::MediaMemoryLimit));
        assert!(matches!(
            remember_failure(&mut last, FliqError::Cancelled),
            Err(FliqError::Cancelled)
        ));
        let full = FliqError::media(Code::DiskFull, "No space left on device");
        assert!(remember_failure(&mut last, full).is_err());
        let output = write_media(&input, Format::Mp4, |temp| {
            Ok(std::fs::write(temp, b"complete")?)
        })
        .unwrap();
        assert_eq!(output, input.with_extension("mp4"));
        assert_eq!(std::fs::read(output).unwrap(), b"complete");
        assert_eq!(std::fs::read(input).unwrap(), b"original");
    }

    #[test]
    fn cancellation_kills_child_and_removes_partial() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("movie.mkv");
        std::fs::write(&input, b"original").unwrap();
        let result = write_media(&input, Format::Mp4, |temp| {
            let mut cmd = hidden(&std::env::current_exe()?);
            cmd.args(["--exact", "ffmpeg::tests::cancel_helper"])
                .env("FLIQ_PARTIAL_TEST_FILE", temp);
            execute(&mut cmd, 10.0, |_| {
                temp.metadata().is_ok_and(|m| m.len() > 0)
            })
        });
        assert!(matches!(result, Err(FliqError::Cancelled)));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(std::fs::read(input).unwrap(), b"original");
    }
}
