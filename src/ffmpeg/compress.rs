use super::{encoders, execute, manager, probe_input, social::Frame};
use crate::{
    config::{PerformanceMode, VideoQuality},
    convert::{aspect::Aspect, image::ImageOptions},
    error::{Code, FliqError, Result},
    formats::Format,
    notify::MediaProgress,
    output::write_media_variant,
};
use std::path::{Path, PathBuf};

/// Encoder retries after the first attempt when a size cap is not met.
const RETRIES: usize = 3;
/// Lowest video bitrate (kbit/s) considered watchable.
const MIN_VIDEO_KBPS: u64 = 32;

struct Preset {
    crf: u8,
    speed: &'static str,
    audio_kbps: u64,
    /// Fallback fraction of the source bitrate for encoders without CRF.
    ratio: f64,
}

fn preset(quality: VideoQuality) -> Preset {
    let (crf, speed, audio_kbps, ratio) = match quality {
        VideoQuality::Small => (30, "medium", 96, 0.35),
        VideoQuality::Balanced => (26, "medium", 128, 0.55),
        VideoQuality::High => (22, "slow", 160, 0.75),
    };
    Preset {
        crf,
        speed,
        audio_kbps,
        ratio,
    }
}

fn has_encoder(listing: &str, name: &str) -> bool {
    listing
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(name))
}

/// Video bitrate (kbit/s) that fits `cap` bytes, reserving audio and ~4% mux overhead.
fn video_kbps(cap: u64, duration: f64, audio_kbps: u64) -> Option<u64> {
    if !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    let total = cap as f64 * 8.0 * 0.96 / duration / 1000.0;
    let video = total - audio_kbps as f64;
    (video >= MIN_VIDEO_KBPS as f64).then_some((video as u64).min(200_000))
}

/// Scale the bitrate by the measured overshoot, always dropping at least 10%.
fn next_kbps(current: u64, actual: u64, cap: u64) -> Option<u64> {
    if actual == 0 {
        return None;
    }
    let scaled = (current as f64 * cap as f64 / actual as f64 * 0.95) as u64;
    let next = scaled.min(current.saturating_mul(9) / 10);
    (next >= MIN_VIDEO_KBPS).then_some(next)
}

fn enough_savings(input: u64, output: u64) -> bool {
    input > 0 && u128::from(output) * 100 <= u128::from(input) * 97
}

fn video_args(
    encoder: &str,
    preset: &Preset,
    kbps: Option<u64>,
    frame: Option<&Frame>,
) -> Vec<String> {
    let mut args: Vec<String> = [
        "-map", "0:V:0", "-map", "0:a:0?", "-sn", "-dn", "-c:v", encoder,
    ]
    .map(String::from)
    .into();
    match (encoder, kbps) {
        ("libx264", None) => {
            args.extend(["-preset", preset.speed, "-crf"].map(String::from));
            args.push(preset.crf.to_string());
        }
        (_, Some(k)) => {
            if encoder == "libx264" {
                args.extend(["-preset".into(), preset.speed.into()]);
            }
            args.extend([
                "-b:v".into(),
                format!("{k}k"),
                "-maxrate".into(),
                format!("{k}k"),
                "-bufsize".into(),
                format!("{}k", k * 2),
            ]);
        }
        (_, None) => {}
    }
    if encoder == "libx264" {
        // The slow preset looks 50 frames ahead, which alone takes most of the
        // memory limit at 1080p.
        let buffers = frame.map_or("rc-lookahead=20", Frame::x264);
        args.extend(["-x264-params", buffers].map(String::from));
    }
    let filter = frame.map_or("pad=ceil(iw/2)*2:ceil(ih/2)*2", |f| &f.filter);
    args.extend(["-vf", filter, "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a"].map(String::from));
    args.push(format!("{}k", preset.audio_kbps));
    args.extend(frame.iter().flat_map(|f| f.args()));
    args.extend(["-movflags", "+faststart", "-f", "mp4"].map(String::from));
    args
}

fn candidates(listing: &str, mode: PerformanceMode) -> impl Iterator<Item = &'static str> + '_ {
    ["h264_nvenc", "h264_qsv", "h264_amf"]
        .into_iter()
        .filter(move |_| mode == PerformanceMode::Performance)
        .chain(["libx264", "libopenh264"])
        .filter(move |name| has_encoder(listing, name))
}

/// NVENC first gets its frames from NVDEC when `gpu` allows it, and from the
/// software decoder if that attempt fails.
fn attempts<'a>(
    encoders: impl Iterator<Item = &'a str>,
    gpu: impl Fn() -> bool,
) -> Vec<(&'a str, bool)> {
    let mut list = Vec::new();
    for encoder in encoders {
        if encoder == "h264_nvenc" && gpu() {
            list.push((encoder, true));
        }
        list.push((encoder, false));
    }
    list
}

pub(crate) fn compress(
    input: &Path,
    opts: &ImageOptions,
    target_kb: Option<u32>,
    aspect: Option<Aspect>,
    notifications: Option<bool>,
) -> Result<PathBuf> {
    // The platforms encode every upload again, so it has to start out good.
    let preset = preset(match aspect {
        Some(_) => VideoQuality::High,
        None => opts.video_quality,
    });
    let size = std::fs::metadata(input)?.len();
    let cap = match target_kb {
        Some(0) => return Err(FliqError::SizeLimit),
        Some(kb) => Some(u64::from(kb) * 1000),
        None => None,
    };
    if aspect.is_none() && cap.is_some_and(|cap| size <= cap) {
        return Ok(input.to_owned());
    }
    let threads = crate::resources::media_threads(opts);
    let pack = manager::get(notifications.is_some())?;
    let absolute = std::path::absolute(input)?;
    let info = probe_input(pack, &absolute)?;
    if !info.duration.is_finite() || info.duration <= 0.0 {
        return Err(FliqError::media(
            Code::UnknownDuration,
            "Unknown video duration",
        ));
    }
    if info.video_codec.is_none() {
        return Err(FliqError::media(Code::NoVideo, "input has no video stream"));
    }
    let listing = encoders(pack)?;
    let frame = aspect.map(|aspect| Frame::new(aspect, &info));
    // FFmpeg finds the table by its name in the folder where it runs.
    let table = match (&frame, info.hdr) {
        (Some(_), Some(hdr)) => {
            let dir = tempfile::tempdir()?;
            hdr.write(dir.path())?;
            Some(dir)
        }
        _ => None,
    };
    let suffix = match aspect {
        Some(aspect) => aspect.ratio.suffix(),
        None if cap.is_some() => "-fitted".into(),
        None => "-compressed".into(),
    };
    let pixels = frame.as_ref().map_or(info.pixels, |f| f.pixels());
    let audio = if info.audio_codec.is_some() {
        preset.audio_kbps
    } else {
        0
    };
    let mut progress = MediaProgress::new(
        &input.file_name().unwrap_or_default().to_string_lossy(),
        notifications == Some(true),
    );
    // The encoder list describes compiled support. A device may still be absent
    // or busy. Retry only encoder failures, never cancellation or I/O errors.
    let mut last = FliqError::media(Code::NoEncoder, "No H.264 encoder available");
    // Changing the shape or the colors needs the frames in system memory.
    let gpu = || frame.is_none() && super::decodes_on_gpu(pack, &absolute, &info);
    for (encoder, gpu) in attempts(candidates(listing, opts.performance_mode), gpu) {
        if let Err(err) = super::check_frame_size(encoder, pixels) {
            super::remember_failure(&mut last, err)?;
            continue;
        }
        let mut kbps = match cap {
            Some(cap) => {
                let kbps = video_kbps(cap, info.duration, audio).ok_or(FliqError::SizeLimit)?;
                Some(frame.as_ref().map_or(kbps, |f| kbps.min(f.kbps())))
            }
            None if frame.is_some() && encoder != "libx264" => frame.as_ref().map(Frame::kbps),
            // Without CRF support, derive a bitrate from the source's average rate.
            None if encoder != "libx264" => {
                let source = size as f64 * 8.0 / info.duration.max(0.001) / 1000.0;
                let video = ((source * preset.ratio) as u64).saturating_sub(audio);
                Some(video.clamp(MIN_VIDEO_KBPS, 200_000))
            }
            None => None,
        };
        let mut skipped = false;
        let output = write_media_variant(input, Format::Mp4, &suffix, |temp| {
            for attempt in 0..=RETRIES {
                let hwaccel: &[&str] = if gpu { &super::CUDA_DECODE } else { &[] };
                let mut cmd = super::media_command(pack, &absolute, &threads, "1", hwaccel);
                if let Some(dir) = &table {
                    cmd.current_dir(dir.path());
                }
                let mut args = video_args(encoder, &preset, kbps, frame.as_ref());
                super::plan::tune_video(&mut args, encoder, pixels, false);
                if gpu {
                    args = super::plan::keep_frames_on_gpu(&args);
                }
                cmd.args(["-threads", &threads]).args(args).arg(temp);
                let span = if cap.is_some() { RETRIES + 1 } else { 1 };
                execute(&mut cmd, info.duration, |percent| {
                    progress.update((attempt * 100 + percent) / span);
                    progress.cancelled()
                })?;
                if progress.cancelled() {
                    return Err(FliqError::Cancelled);
                }
                let actual = std::fs::metadata(temp)?.len();
                let fits = cap.is_none_or(|cap| actual <= cap);
                if fits {
                    if cap.is_none() && frame.is_none() && !enough_savings(size, actual) {
                        skipped = true;
                        return Err(FliqError::Cancelled);
                    }
                    return Ok(());
                }
                let (Some(cap), Some(current)) = (cap, kbps) else {
                    break;
                };
                kbps = Some(next_kbps(current, actual, cap).ok_or(FliqError::SizeLimit)?);
            }
            Err(FliqError::SizeLimit)
        });
        match output {
            Err(FliqError::Cancelled) if skipped => return Ok(input.to_owned()),
            Ok(path) => {
                progress.update(100);
                return Ok(path);
            }
            Err(err) => super::remember_failure(&mut last, err)?,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the pinned video pack installed under LOCALAPPDATA"]
    fn real_video_limit_and_collision() {
        let pack = manager::get(false).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("video sample.mp4");
        let status = pack
            .command("ffmpeg.exe")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=24:duration=4",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-c:v",
                "mpeg4",
                "-q:v",
                "2",
                "-c:a",
                "aac",
            ])
            .arg(&input)
            .status()
            .unwrap();
        assert!(status.success());
        let original = std::fs::read(&input).unwrap();
        assert!(original.len() > 200_000);
        let quality = &ImageOptions::default();
        assert!(matches!(
            compress(&input, quality, Some(1), None, None),
            Err(FliqError::SizeLimit)
        ));
        let existing = dir.path().join("video sample-fitted.mp4");
        assert!(!existing.exists());
        std::fs::write(&existing, b"keep").unwrap();
        let output = compress(&input, quality, Some(200), None, None).unwrap();
        assert_ne!(output, existing);
        assert!(std::fs::metadata(&output).unwrap().len() <= 200_000);
        let probe = probe_input(pack, &output).unwrap();
        assert_eq!(probe.video_codec.as_deref(), Some("h264"));
        assert_eq!(probe.audio_codec.as_deref(), Some("aac"));
        assert!((probe.duration - 4.0).abs() < 0.15);
        assert_eq!(std::fs::read(&existing).unwrap(), b"keep");
        assert_eq!(std::fs::read(&input).unwrap(), original);
    }

    #[test]
    fn presets_map_quality_levels() {
        assert_eq!(preset(VideoQuality::Small).crf, 30);
        assert_eq!(preset(VideoQuality::Balanced).crf, 26);
        assert_eq!(preset(VideoQuality::High).crf, 22);
    }

    #[test]
    fn bitrate_uses_decimal_kb_and_reserves_audio() {
        // 1000 KB over 10 s = 800 kbit/s total, 768 after overhead, minus 128 audio.
        assert_eq!(video_kbps(1_000_000, 10.0, 128), Some(640));
        assert_eq!(video_kbps(10_000, 60.0, 128), None);
        assert_eq!(video_kbps(1_000_000, 0.0, 128), None);
    }

    #[test]
    fn retry_bitrate_always_shrinks() {
        assert_eq!(next_kbps(1000, 1_100_000, 1_000_000), Some(863));
        assert_eq!(next_kbps(1000, 1_010_000, 1_000_000), Some(900));
        assert_eq!(next_kbps(33, 2_000_000, 1_000_000), None);
        assert_eq!(next_kbps(1000, 0, 1), None);
    }

    #[test]
    fn savings_and_encoder_detection() {
        assert!(enough_savings(1000, 970));
        assert!(!enough_savings(1000, 971));
        assert!(!enough_savings(0, 0));
        let listing = " V....D libx264              libx264 H.264\n A....D aac  AAC";
        assert!(has_encoder(listing, "libx264"));
        assert!(!has_encoder(listing, "libopenh264"));
    }

    #[test]
    fn hardware_requires_performance_and_keeps_software_fallback() {
        let listing = " V....D libopenh264 encoder\n V....D h264_nvenc hardware";
        assert_eq!(
            candidates(listing, PerformanceMode::Performance).collect::<Vec<_>>(),
            ["h264_nvenc", "libopenh264"]
        );
        assert_eq!(
            candidates(listing, PerformanceMode::Balanced).collect::<Vec<_>>(),
            ["libopenh264"]
        );
    }

    #[test]
    fn frames_stay_on_the_gpu_only_for_nvenc_and_the_old_attempts_follow() {
        let all = ["h264_nvenc", "h264_qsv", "libx264"];
        assert_eq!(
            attempts(all.into_iter(), || true),
            [
                ("h264_nvenc", true),
                ("h264_nvenc", false),
                ("h264_qsv", false),
                ("libx264", false)
            ]
        );
        assert_eq!(attempts(all.into_iter(), || false).len(), 3);
        // Looking at the input takes time, so nothing asks without NVENC.
        let rest = attempts(all[1..].iter().copied(), || unreachable!());
        assert_eq!(rest.len(), 2);

        for pixels in [1920 * 1080, 3840 * 2160] {
            let p = preset(VideoQuality::Balanced);
            let mut cpu = video_args("h264_nvenc", &p, Some(4000), None);
            super::super::plan::tune_video(&mut cpu, "h264_nvenc", pixels, false);
            let gpu = super::super::plan::keep_frames_on_gpu(&cpu);
            assert!(gpu.windows(2).any(|w| w == ["-vf", "format=cuda"]));
            assert!(!gpu.iter().any(|a| a == "-pix_fmt" || a.contains("pad=")));
            // Everything that decides about quality and size stays the same.
            let rest = |args: &[String]| {
                let mut args = args.to_vec();
                for flag in ["-vf", "-pix_fmt"] {
                    if let Some(at) = args.iter().position(|a| a == flag) {
                        args.drain(at..at + 2);
                    }
                }
                args
            };
            assert_eq!(rest(&gpu), rest(&cpu));
        }
    }

    #[test]
    fn args_switch_between_crf_and_bitrate() {
        let p = preset(VideoQuality::Balanced);
        let crf = video_args("libx264", &p, None, None);
        assert!(crf.windows(2).any(|w| w == ["-crf", "26"]));
        assert!(crf.windows(2).any(|w| w == ["-map", "0:a:0?"]));
        let abr = video_args("libopenh264", &p, Some(500), None);
        assert!(abr.windows(2).any(|w| w == ["-b:v", "500k"]));
        assert!(!abr.iter().any(|a| a == "-crf"));
    }
}
