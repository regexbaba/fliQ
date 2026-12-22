pub(crate) mod compress;
pub(crate) mod manager;
mod plan;

use crate::{
    error::{FliqError, Result},
    formats::Format,
    notify::MediaProgress,
    output::write_media,
};
use std::{
    io::{BufRead, BufReader, Read, Seek},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        OnceLock,
    },
    thread,
    time::Duration,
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
        .map_err(|e| FliqError::Media(e.clone()))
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
        FliqError::Media(_) | FliqError::MediaMemoryLimit => {
            if !matches!(last, FliqError::MediaMemoryLimit) {
                *last = error;
            }
            Ok(())
        }
        other => Err(other),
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
        .spawn()?;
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
        return Err(FliqError::Media(format!(
            "FFmpeg exited with {status}: {}",
            String::from_utf8_lossy(&detail).trim()
        )));
    }
    Ok(())
}

fn probe_input(pack: &manager::Pack, absolute: &Path) -> Result<plan::Probe> {
    let probe = pack
        .command("ffprobe.exe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,width,height,duration:stream_disposition=attached_pic:format=duration",
            "-of",
            "json",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(absolute)
        .output()?;
    if !probe.status.success() {
        return Err(FliqError::Media(format!(
            "ffprobe: {}",
            String::from_utf8_lossy(&probe.stderr).trim()
        )));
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
        "-i",
    ])
    .arg(input);
    cmd
}

// The pinned Windows pack rejects larger frames in OpenH264. Keep trying
// hardware encoders first, and never silently resize the user's video.
fn check_frame_size(encoder: &str, pixels: u64) -> Result<()> {
    if encoder == "libopenh264" && pixels > 9_437_184 {
        return Err(FliqError::Media(
            "No usable H.264 encoder for this resolution. OpenH264 supports at most 9,437,184 pixels per frame. Try a smaller source or a compatible hardware encoder.".into(),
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
    let plans = plan::plans(&info, to, encoders(pack)?)?;
    let mut progress = MediaProgress::new(
        &input.file_name().unwrap_or_default().to_string_lossy(),
        notifications == Some(true),
    );
    let command = |parallel| {
        let decoder = if parallel {
            crate::resources::decoder_threads(opts, info.video_codec.as_deref())
        } else {
            "1".to_owned()
        };
        media_command(pack, &absolute, &threads, &decoder)
    };
    // Build the palette separately so a long clip never has to buffer all
    // frames while waiting for palettegen to flush at the end of the video.
    let palette = if to == Format::Gif {
        let palette = tempfile::Builder::new().suffix(".png").tempfile()?;
        execute(
            command(false)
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
        let mut cmd = command(plan.parallel_decode);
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
    fn oversized_frames_only_rule_out_the_pinned_software_encoder() {
        assert!(check_frame_size("libopenh264", 4096 * 2304).is_ok());
        assert!(check_frame_size("libopenh264", 4096 * 2304 + 1).is_err());
        assert!(check_frame_size("h264_nvenc", 7680 * 4320).is_ok());
        assert!(check_frame_size("copy", 7680 * 4320).is_ok());
    }

    #[test]
    fn parses_progress() {
        assert_eq!(read_percent("out_time_us=250000", 1.0), Some(25));
        assert_eq!(read_percent("out_time_us=N/A", 1.0), None);
        assert_eq!(read_percent("out_time_us=5", 0.0), None);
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
