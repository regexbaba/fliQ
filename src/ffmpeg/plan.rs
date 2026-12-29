use crate::error::{Code, FliqError, Result};
use crate::formats::Format;
use serde::Deserialize;
use std::collections::HashSet;

// libx264 comes only with an FFmpeg that was already on the computer.
const H264_ENCODERS: [&str; 5] = [
    "h264_nvenc",
    "h264_qsv",
    "h264_amf",
    "libx264",
    "libopenh264",
];
// Below this size starting the GPU decoder costs more than it saves.
pub(super) const MIN_GPU_DECODE_PIXELS: u64 = 1280 * 720;
// NVENC accepts no larger H.264 frames, so decoding them first is wasted work.
const MAX_NVENC_H264_SIDE: u32 = 4096;
pub(super) const GIF_FILTER: &str = "fps=15,scale='min(720,iw)':-1:flags=lanczos";

/// Media stream summary extracted from `ffprobe -show_streams -show_format -of json`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Probe {
    pub duration: f64,
    pub pixels: u64,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    /// NVDEC can decode the video without changing what the encoder receives.
    pub gpu_decodable: bool,
    /// Average frames per second as FFmpeg writes them, such as `30000/1001`.
    pub rate: Option<String>,
    /// Brightness beyond what a normal screen shows, as iPhones record it.
    pub hdr: Option<super::tone::Hdr>,
    /// HD video without a label for its colors.
    pub hd_colors: bool,
}

/// How FFmpeg decodes the input for one attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Decode {
    Single,
    Parallel,
    /// Decode with NVDEC and keep frames in GPU memory for NVENC.
    Cuda,
}

/// A single FFmpeg encoding or remuxing attempt (args placed after input and before output).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Plan {
    pub args: Vec<String>,
    pub remux: bool,
    pub decode: Decode,
}

#[derive(Deserialize)]
struct FfprobeOutput {
    #[serde(default)]
    streams: Vec<FfprobeStream>,
    #[serde(default)]
    format: Option<FfprobeFormat>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    codec_type: Option<String>,
    #[serde(default)]
    codec_name: Option<String>,
    #[serde(default)]
    duration: Option<serde_json::Value>,
    #[serde(default)]
    disposition: Option<FfprobeDisposition>,
    #[serde(default)]
    pix_fmt: Option<String>,
    #[serde(default)]
    field_order: Option<String>,
    #[serde(default)]
    avg_frame_rate: Option<String>,
    #[serde(default)]
    color_space: Option<String>,
    #[serde(default)]
    color_transfer: Option<String>,
    #[serde(default)]
    side_data_list: Vec<FfprobeSideData>,
}

#[derive(Deserialize)]
struct FfprobeSideData {
    #[serde(default)]
    side_data_type: String,
}

impl FfprobeStream {
    // FFmpeg rotates and crops frames in system memory only, and NVDEC rounds
    // odd sizes up. Leave those inputs, and anything not verified to give the
    // encoder identical 8-bit 4:2:0 frames, on the software decoder.
    fn gpu_decodable(&self) -> bool {
        let codec = self.codec_name.as_deref().unwrap_or_default();
        let side_fits = |side: Option<u32>| {
            side.is_some_and(|n| n > 0 && n % 2 == 0 && n <= MAX_NVENC_H264_SIDE)
        };
        side_fits(self.width)
            && side_fits(self.height)
            && matches!(codec, "h264" | "hevc" | "vp9" | "av1")
            && matches!(self.pix_fmt.as_deref(), Some("yuv420p" | "yuvj420p"))
            && matches!(
                self.field_order.as_deref(),
                None | Some("progressive" | "unknown")
            )
            && !self.side_data_list.iter().any(|data| {
                matches!(
                    data.side_data_type.as_str(),
                    "Display Matrix" | "Frame Cropping"
                )
            })
    }
}

#[derive(Deserialize)]
struct FfprobeDisposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    #[serde(default)]
    duration: Option<serde_json::Value>,
}

/// Parse the JSON output of `ffprobe -show_streams -show_format -of json`.
pub(super) fn probe(json: &[u8]) -> Result<Probe> {
    let parsed: FfprobeOutput = serde_json::from_slice(json).map_err(|err| {
        FliqError::media(
            Code::MediaUnreadable,
            format!("invalid ffprobe JSON: {err}"),
        )
    })?;

    let format_duration = parsed
        .format
        .as_ref()
        .and_then(|fmt| parse_duration(fmt.duration.as_ref()));

    let mut max_stream_duration: Option<f64> = None;
    let mut pixels = 0;
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut gpu_decodable = false;
    let mut rate = None;
    let mut hdr = None;
    let mut hd_colors = false;

    for stream in parsed.streams {
        if let Some(secs) = parse_duration(stream.duration.as_ref()) {
            max_stream_duration = Some(max_stream_duration.map_or(secs, |cur| cur.max(secs)));
        }

        let is_attached_pic = stream
            .disposition
            .as_ref()
            .is_some_and(|disp| disp.attached_pic != 0);

        match stream.codec_type.as_deref() {
            Some("video") if video_codec.is_none() && !is_attached_pic => {
                pixels = u64::from(stream.width.unwrap_or_default())
                    * u64::from(stream.height.unwrap_or_default());
                gpu_decodable = stream.gpu_decodable();
                rate = stream.avg_frame_rate;
                hdr = super::tone::Hdr::from_transfer(stream.color_transfer.as_deref());
                hd_colors = pixels >= 800_000
                    && matches!(stream.color_space.as_deref(), None | Some("unknown"));
                video_codec = normalize_codec(stream.codec_name);
            }
            Some("audio") if audio_codec.is_none() => {
                audio_codec = normalize_codec(stream.codec_name);
            }
            _ => {}
        }
    }

    let duration = format_duration.or(max_stream_duration).unwrap_or(0.0);

    Ok(Probe {
        pixels,
        duration,
        video_codec,
        audio_codec,
        gpu_decodable,
        rate,
        hdr,
        hd_colors,
    })
}

/// Build ordered FFmpeg argument plans for converting `info` to `to` using available `encoders`.
///
/// `encoders` is the raw output of `ffmpeg -encoders`. Returned `Plan::args` belong after the
/// input specification and before the output path, with an explicit `-f <muxer>` for extensionless
/// temporary output files.
pub(super) fn plans(info: &Probe, to: Format, encoders: &str) -> Result<Vec<Plan>> {
    let available = parse_encoders(encoders);

    match to {
        Format::Mp4 => plan_mp4_mov(info, "mp4", &available),
        Format::Mov => plan_mp4_mov(info, "mov", &available),
        Format::Mkv => plan_h264_container(info, "matroska", false, &available, false),
        Format::Avi => plan_h264_container(info, "avi", false, &available, true),
        Format::Webm => plan_webm(info, &available),
        Format::Gif => plan_gif(info, &available),
        Format::Mp3 => plan_audio(info, &available, "libmp3lame", &["-q:a", "2"], "mp3"),
        Format::Flac => plan_audio(info, &available, "flac", &[], "flac"),
        Format::Wav => plan_audio(info, &available, "pcm_s16le", &[], "wav"),
        // FFmpeg's M4A muxer is named "ipod" and writes the M4A ftyp brand.
        Format::M4a => plan_audio(
            info,
            &available,
            "aac",
            &["-b:a", "192k", "-movflags", "+faststart"],
            "ipod",
        ),
        Format::Ogg => plan_audio(info, &available, "libvorbis", &["-q:a", "5"], "ogg"),
        _ => Err(FliqError::media(
            Code::NotAvailable,
            format!("format {to:?} is not supported for media encoding"),
        )),
    }
}

fn plan_mp4_mov(info: &Probe, muxer: &str, available: &HashSet<&str>) -> Result<Vec<Plan>> {
    require_video(info)?;

    if can_remux_mp4_mov(info) {
        let mut args = Vec::new();
        push_args(&mut args, &["-map", "0:V:0"]);
        if info.audio_codec.is_some() {
            push_args(&mut args, &["-map", "0:a:0"]);
        } else {
            push_args(&mut args, &["-an"]);
        }
        push_args(&mut args, &["-c", "copy"]);
        if info.video_codec.as_deref() == Some("hevc") {
            push_args(&mut args, &["-tag:v", "hvc1"]);
        }
        push_args(&mut args, &["-movflags", "+faststart", "-f", muxer]);
        return Ok(vec![Plan {
            args,
            remux: true,
            decode: Decode::Single,
        }]);
    }

    plan_h264_container(info, muxer, true, available, false)
}

fn plan_h264_container(
    info: &Probe,
    muxer: &str,
    faststart: bool,
    available: &HashSet<&str>,
    prefer_mp3_audio: bool,
) -> Result<Vec<Plan>> {
    require_video(info)?;

    let video_encoders: Vec<&str> = H264_ENCODERS
        .iter()
        .copied()
        .filter(|&enc| available.contains(enc))
        .collect();
    if video_encoders.is_empty() {
        return Err(FliqError::media(
            Code::NoEncoder,
            "no supported H.264 encoder available (tried h264_nvenc, h264_qsv, h264_amf, libx264, libopenh264)",
        ));
    }

    let audio_encoder = if info.audio_codec.is_some() {
        if prefer_mp3_audio {
            if available.contains("libmp3lame") {
                Some("libmp3lame")
            } else if available.contains("aac") {
                Some("aac")
            } else {
                return Err(FliqError::media(
                    Code::NoEncoder,
                    "no supported AVI audio encoder available (tried libmp3lame, aac)",
                ));
            }
        } else {
            require_encoder(available, "aac")?;
            Some("aac")
        }
    } else {
        None
    };

    let mut out = Vec::with_capacity(video_encoders.len());
    for encoder in video_encoders {
        let mut args = Vec::new();
        push_args(&mut args, &["-map", "0:V:0"]);
        if audio_encoder.is_some() {
            push_args(&mut args, &["-map", "0:a:0"]);
        }

        let parallel_decode =
            encoder == "h264_nvenc" && (2_100_001..=8_400_000).contains(&info.pixels);
        push_h264_encoder_args(&mut args, encoder, parallel_decode);
        tune_video(&mut args, encoder, info.pixels, parallel_decode);

        if let Some(aenc) = audio_encoder {
            push_args(&mut args, &["-c:a", aenc, "-b:a", "192k"]);
        } else {
            push_args(&mut args, &["-an"]);
        }

        if faststart {
            push_args(&mut args, &["-movflags", "+faststart"]);
        }
        push_args(&mut args, &["-f", muxer]);

        if encoder == "h264_nvenc" && info.gpu_decodable && info.pixels >= MIN_GPU_DECODE_PIXELS {
            out.push(Plan {
                args: keep_frames_on_gpu(&args),
                remux: false,
                decode: Decode::Cuda,
            });
        }
        out.push(Plan {
            args,
            remux: false,
            decode: if parallel_decode {
                Decode::Parallel
            } else {
                Decode::Single
            },
        });
    }

    Ok(out)
}

// Same encoder settings without the copy through system memory. The filter
// rejects system frames, so an input NVDEC cannot handle fails at once and the
// next plan runs, instead of FFmpeg silently decoding on one CPU thread.
// Unlike scale_cuda it needs no GPU program, which takes seconds to compile.
pub(super) fn keep_frames_on_gpu(args: &[String]) -> Vec<String> {
    let mut out = args.to_vec();
    for flag in ["-pix_fmt", "-vf"] {
        if let Some(pos) = out.iter().position(|arg| arg == flag) {
            out.drain(pos..pos + 2);
        }
    }
    let end = out.iter().position(|arg| arg == "-f").unwrap_or(out.len());
    out.splice(end..end, ["-vf", "format=cuda"].map(String::from));
    out
}

fn push_h264_encoder_args(args: &mut Vec<String>, encoder: &str, fast: bool) {
    match encoder {
        "h264_nvenc" => push_args(
            args,
            &[
                "-c:v",
                "h264_nvenc",
                "-preset",
                if fast { "p2" } else { "p4" },
                "-rc",
                "vbr",
                // Offset the extra bits from disabling B-frames on the
                // fast path without extra passes or a larger frame queue.
                "-cq",
                if fast { "24" } else { "23" },
                "-b:v",
                "0",
                "-pix_fmt",
                "yuv420p",
            ],
        ),
        "h264_qsv" => push_args(
            args,
            &[
                "-c:v",
                "h264_qsv",
                "-global_quality",
                "23",
                "-pix_fmt",
                "nv12",
            ],
        ),
        "h264_amf" => push_args(
            args,
            &[
                "-c:v", "h264_amf", "-quality", "balanced", "-rc", "cqp", "-qp_i", "23", "-qp_p",
                "23", "-pix_fmt", "yuv420p",
            ],
        ),
        "libx264" => push_args(
            args,
            &[
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "22", "-pix_fmt", "yuv420p",
            ],
        ),
        "libopenh264" => push_args(
            args,
            &["-c:v", "libopenh264", "-b:v", "4M", "-pix_fmt", "yuv420p"],
        ),
        other => push_args(args, &["-c:v", other, "-pix_fmt", "yuv420p"]),
    }
}

// Keep small clips on the original encoder settings. For UHD, upload
// YUV frames directly instead of retaining a second queue in host memory.
pub(super) fn tune_video(args: &mut Vec<String>, encoder: &str, pixels: u64, fast: bool) {
    if pixels > 0 && pixels <= 2_100_000 {
        return;
    }
    match encoder {
        "h264_nvenc" => {
            if let Some(pos) = args.iter().position(|s| s == "-pix_fmt") {
                args.drain(pos..pos + 2);
            }
            if let Some(pos) = args.iter().position(|s| s == "-vf") {
                args[pos + 1].push_str(",format=yuv420p,hwupload_cuda");
            } else {
                push_args(args, &["-vf", "format=yuv420p,hwupload_cuda"]);
            }
            // Overlap decode with NVENC within the existing four surfaces.
            // Disabling B-frame reordering leaves room for parallel decoding.
            let bframes = if fast || pixels > 8_400_000 { "0" } else { "1" };
            let delay = if fast { "3" } else { "0" };
            push_args(args, &["-surfaces", "4", "-delay", delay, "-bf", bframes]);
        }
        "h264_qsv" => push_args(args, &["-async_depth", "1"]),
        "libx264" => push_args(args, &["-rc-lookahead", "2", "-refs", "2"]),
        "libvpx-vp9" => push_args(args, &["-lag-in-frames", "0"]),
        _ => {}
    }
}

fn plan_webm(info: &Probe, available: &HashSet<&str>) -> Result<Vec<Plan>> {
    require_video(info)?;
    require_encoder(available, "libvpx-vp9")?;

    let has_audio = info.audio_codec.is_some();
    if has_audio {
        require_encoder(available, "libopus")?;
    }

    let mut args = Vec::new();
    push_args(&mut args, &["-map", "0:V:0"]);
    if has_audio {
        push_args(&mut args, &["-map", "0:a:0"]);
    }
    push_args(
        &mut args,
        &[
            "-c:v",
            "libvpx-vp9",
            "-crf",
            "32",
            "-b:v",
            "0",
            "-row-mt",
            "1",
            "-pix_fmt",
            "yuv420p",
        ],
    );
    tune_video(&mut args, "libvpx-vp9", info.pixels, false);
    if has_audio {
        push_args(&mut args, &["-c:a", "libopus", "-b:a", "128k"]);
    } else {
        push_args(&mut args, &["-an"]);
    }
    push_args(&mut args, &["-f", "webm"]);

    Ok(vec![Plan {
        args,
        remux: false,
        decode: Decode::Single,
    }])
}

fn plan_gif(info: &Probe, available: &HashSet<&str>) -> Result<Vec<Plan>> {
    require_video(info)?;
    require_encoder(available, "gif")?;

    let mut args = Vec::new();
    push_args(
        &mut args,
        &[
            "-filter_complex",
            &format!("[0:V:0]{GIF_FILTER}[v];[v][1:v]paletteuse[out]"),
            "-map",
            "[out]",
            "-an",
            "-loop",
            "0",
            "-f",
            "gif",
        ],
    );

    Ok(vec![Plan {
        args,
        remux: false,
        decode: Decode::Single,
    }])
}

fn plan_audio(
    info: &Probe,
    available: &HashSet<&str>,
    encoder: &str,
    extra: &[&str],
    muxer: &str,
) -> Result<Vec<Plan>> {
    if info.audio_codec.is_none() {
        return Err(FliqError::media(Code::NoAudio, "input has no audio stream"));
    }
    require_encoder(available, encoder)?;

    let mut args = Vec::new();
    push_args(&mut args, &["-map", "0:a:0", "-vn", "-c:a", encoder]);
    push_args(&mut args, extra);
    push_args(&mut args, &["-f", muxer]);

    Ok(vec![Plan {
        args,
        remux: false,
        decode: Decode::Single,
    }])
}

fn can_remux_mp4_mov(info: &Probe) -> bool {
    let video_ok = matches!(info.video_codec.as_deref(), Some("h264" | "hevc"));
    let audio_ok = matches!(info.audio_codec.as_deref(), None | Some("aac"));
    video_ok && audio_ok
}

fn require_video(info: &Probe) -> Result<()> {
    if info.video_codec.is_none() {
        return Err(FliqError::media(Code::NoVideo, "input has no video stream"));
    }
    Ok(())
}

fn require_encoder(available: &HashSet<&str>, name: &str) -> Result<()> {
    if available.contains(name) {
        Ok(())
    } else {
        Err(FliqError::media(
            Code::NoEncoder,
            format!("required FFmpeg encoder '{name}' is not available"),
        ))
    }
}

fn parse_encoders(listing: &str) -> HashSet<&str> {
    let mut set = HashSet::new();
    for line in listing.lines() {
        let mut parts = line.split_whitespace();
        let (Some(flags), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        if name == "=" || flags.len() != 6 {
            continue;
        }
        if let [first, rest @ ..] = flags.as_bytes() {
            let valid_type = matches!(first, b'V' | b'A' | b'S');
            let valid_flags = rest.iter().all(|&b| b == b'.' || b.is_ascii_uppercase());
            if valid_type && valid_flags {
                set.insert(name);
            }
        }
    }
    set
}

fn parse_duration(value: Option<&serde_json::Value>) -> Option<f64> {
    let secs = match value? {
        serde_json::Value::String(text) => text.trim().parse::<f64>().ok()?,
        serde_json::Value::Number(num) => num.as_f64()?,
        _ => return None,
    };
    if secs.is_finite() && secs >= 0.0 {
        Some(secs)
    } else {
        None
    }
}

fn normalize_codec(codec: Option<String>) -> Option<String> {
    let name = codec?.trim().to_ascii_lowercase();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn push_args(dst: &mut Vec<String>, items: &[&str]) {
    dst.extend(items.iter().map(|&item| item.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_ENCODERS: &str = r#"
Encoders:
 V..... = Video
 A..... = Audio
 S..... = Subtitle
 .F.... = Frame-level multithreading
 ..S... = Slice-level multithreading
 ...X.. = Codec is experimental
 ....B. = Supports draw_horiz_band
 .....D = Supports direct rendering method 1
 ------
 V....D h264_nvenc           NVIDIA NVENC H.264 encoder (codec h264)
 V..... h264_qsv             H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10 (Intel Quick Sync Video acceleration) (codec h264)
 V....D h264_amf             AMD AMF H.264 Encoder (codec h264)
 V..... libopenh264          OpenH264 H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10 (codec h264)
 V.S... libvpx-vp9           libvpx VP9 (codec vp9)
 V....D gif                  CompuServe GIF (Graphics Interchange Format)
 A....D aac                  AAC (Advanced Audio Coding)
 A....D libmp3lame           libmp3lame MP3 (MPEG audio layer 3) (codec mp3)
 A....D libopus              libopus Opus (codec opus)
 A....D libvorbis            libvorbis (codec vorbis)
 A....D flac                 FLAC (Free Lossless Audio Codec)
 A....D pcm_s16le            PCM signed 16-bit little-endian
"#;

    const H264_AAC_MKV_JSON: &[u8] = br#"{
        "streams": [
            {
                "index": 0,
                "codec_name": "h264",
                "codec_type": "video",
                "duration": "123.450000"
            },
            {
                "index": 1,
                "codec_name": "aac",
                "codec_type": "audio",
                "duration": "123.456000"
            },
            {
                "index": 2,
                "codec_name": "ac3",
                "codec_type": "audio",
                "duration": "123.456000"
            },
            {
                "index": 3,
                "codec_name": "subrip",
                "codec_type": "subtitle"
            }
        ],
        "format": {
            "filename": "clip.mkv",
            "format_name": "matroska,webm",
            "duration": "123.456000"
        }
    }"#;

    fn has_pair(args: &[String], flag: &str, value: &str) -> bool {
        args.windows(2).any(|w| w[0] == flag && w[1] == value)
    }

    fn value_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        args.windows(2)
            .find(|w| w[0] == flag)
            .map(|w| w[1].as_str())
    }

    #[test]
    fn h264_aac_mkv_probes_and_remuxes_to_mp4_and_mov() {
        let info = probe(H264_AAC_MKV_JSON).unwrap();
        assert!((info.duration - 123.456).abs() < 1e-6);
        assert_eq!(info.video_codec.as_deref(), Some("h264"));
        assert_eq!(info.audio_codec.as_deref(), Some("aac"));

        let mp4 = plans(&info, Format::Mp4, FULL_ENCODERS).unwrap();
        assert_eq!(mp4.len(), 1);
        assert!(mp4[0].remux);
        assert!(has_pair(&mp4[0].args, "-c", "copy"));
        assert!(has_pair(&mp4[0].args, "-f", "mp4"));
        assert!(has_pair(&mp4[0].args, "-movflags", "+faststart"));
        assert!(has_pair(&mp4[0].args, "-map", "0:V:0"));
        assert!(has_pair(&mp4[0].args, "-map", "0:a:0"));

        // Remux does not require any video/audio encoders to be listed.
        let mov = plans(&info, Format::Mov, "").unwrap();
        assert_eq!(mov.len(), 1);
        assert!(mov[0].remux);
        assert!(has_pair(&mov[0].args, "-c", "copy"));
        assert!(has_pair(&mov[0].args, "-f", "mov"));
    }

    #[test]
    fn probe_skips_attached_pic_and_falls_back_to_stream_duration() {
        let json = br#"{
            "streams": [
                {
                    "index": 0,
                    "codec_name": "mjpeg",
                    "codec_type": "video",
                    "disposition": { "attached_pic": 1 }
                },
                {
                    "index": 1,
                    "codec_name": "MP3",
                    "codec_type": "audio",
                    "duration": "42.5"
                }
            ],
            "format": {
                "duration": "N/A"
            }
        }"#;

        let info = probe(json).unwrap();
        assert!((info.duration - 42.5).abs() < 1e-6);
        assert_eq!(info.video_codec, None);
        assert_eq!(info.audio_codec.as_deref(), Some("mp3"));
    }

    #[test]
    fn uhd_limits_keep_padding_and_skip_cover_art() {
        let info = probe(br#"{"streams":[{"codec_type":"video","codec_name":"mjpeg","width":48,"height":48,"disposition":{"attached_pic":1}},{"codec_type":"video","codec_name":"mpeg4","width":3840,"height":2160}]}"#).unwrap();
        assert_eq!(info.pixels, 8294400);
        let mut args = vec![
            "-vf".into(),
            "pad=iw:ih".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ];
        tune_video(&mut args, "h264_nvenc", info.pixels, false);
        assert!(args.contains(&"pad=iw:ih,format=yuv420p,hwupload_cuda".to_string()));
        assert!(!args.contains(&"-pix_fmt".to_string()));
        assert!(args.windows(2).any(|w| w == ["-bf", "1"]));
    }

    #[test]
    fn fast_decode_only_for_known_large_nvenc_conversions() {
        for (pixels, fast) in [
            (0, false),
            (1920 * 1080, false),
            (3840 * 2160, true),
            (7680 * 4320, false),
        ] {
            let info = Probe {
                duration: 120.,
                pixels,
                video_codec: Some("mpeg4".into()),
                audio_codec: None,
                gpu_decodable: false,
                rate: None,
                hdr: None,
                hd_colors: false,
            };
            let attempts = plans(&info, Format::Mov, FULL_ENCODERS).unwrap();
            let first = &attempts[0];
            assert_eq!(first.decode == Decode::Parallel, fast);
            assert!(has_pair(
                &first.args,
                "-preset",
                if fast { "p2" } else { "p4" }
            ));
            assert!(has_pair(&first.args, "-cq", if fast { "24" } else { "23" }));
            assert!(has_pair(&first.args, "-rc", "vbr"));
            assert!(has_pair(&first.args, "-b:v", "0"));
            assert!(attempts[1..].iter().all(|p| p.decode == Decode::Single));
            if fast {
                for (flag, value) in [("-surfaces", "4"), ("-delay", "3"), ("-bf", "0")] {
                    assert!(has_pair(&first.args, flag, value));
                }
            }
        }
    }

    fn video_probe(extra: &str) -> Probe {
        let json = format!(
            r#"{{"streams":[{{"codec_type":"video","width":3840,"height":2160,{extra}}}],"format":{{"duration":"9"}}}}"#
        );
        probe(json.as_bytes()).unwrap()
    }

    #[test]
    fn gpu_decoding_is_limited_to_frames_the_encoder_would_receive_unchanged() {
        for codec in ["h264", "hevc", "vp9", "av1"] {
            for pix_fmt in ["yuv420p", "yuvj420p"] {
                let stream = format!(r#""codec_name":"{codec}","pix_fmt":"{pix_fmt}""#);
                assert!(video_probe(&stream).gpu_decodable, "{stream}");
            }
        }
        assert!(
            video_probe(
                r#""codec_name":"hevc","pix_fmt":"yuv420p","field_order":"progressive","side_data_list":[{"side_data_type":"CPB properties"}]"#
            )
            .gpu_decodable
        );
        for stream in [
            r#""codec_name":"mpeg4","pix_fmt":"yuv420p""#,
            r#""codec_name":"hevc""#,
            r#""codec_name":"hevc","pix_fmt":"yuv420p10le""#,
            r#""codec_name":"h264","pix_fmt":"yuv422p""#,
            r#""codec_name":"h264","pix_fmt":"yuv420p","field_order":"tt""#,
            // A phone video held upright. FFmpeg rotates it in system memory.
            r#""codec_name":"hevc","pix_fmt":"yuv420p","side_data_list":[{"side_data_type":"Display Matrix","rotation":90}]"#,
            r#""codec_name":"hevc","pix_fmt":"yuv420p","side_data_list":[{"side_data_type":"Frame Cropping"}]"#,
        ] {
            assert!(!video_probe(stream).gpu_decodable, "{stream}");
        }
        for (width, height, expected) in [
            (4096, 2160, true),
            (2160, 4096, true),
            (1366, 768, true),
            (1281, 720, false),
            (1280, 721, false),
            (7680, 4320, false),
            (4098, 2160, false),
            (0, 2160, false),
        ] {
            let json = format!(
                r#"{{"streams":[{{"codec_type":"video","codec_name":"vp9","pix_fmt":"yuv420p","width":{width},"height":{height}}}]}}"#
            );
            let info = probe(json.as_bytes()).unwrap();
            assert_eq!(info.gpu_decodable, expected, "{width}x{height}");
        }
    }

    #[test]
    fn gpu_decoding_runs_first_and_keeps_every_existing_fallback() {
        for (pixels, tried) in [
            (0, false),
            (640 * 360, false),
            (1280 * 720, true),
            (1920 * 1080, true),
            (3840 * 2160, true),
        ] {
            let mut info = video_probe(r#""codec_name":"vp9","pix_fmt":"yuv420p""#);
            info.pixels = pixels;
            let with_gpu = plans(&info, Format::Mkv, FULL_ENCODERS).unwrap();
            info.gpu_decodable = false;
            let software = plans(&info, Format::Mkv, FULL_ENCODERS).unwrap();
            assert!(software.iter().all(|p| p.decode != Decode::Cuda));
            if !tried {
                assert_eq!(with_gpu, software);
                continue;
            }
            assert_eq!(with_gpu[1..], software[..]);
            let gpu = &with_gpu[0];
            assert_eq!(gpu.decode, Decode::Cuda);
            assert!(has_pair(&gpu.args, "-vf", "format=cuda"));
            assert!(!gpu
                .args
                .iter()
                .any(|a| a == "-pix_fmt" || a.contains("hwupload")));
            // Quality settings must match the software-decoded attempt.
            for flag in ["-c:v", "-preset", "-rc", "-cq", "-b:v", "-bf", "-surfaces"] {
                assert_eq!(
                    value_after(&gpu.args, flag),
                    value_after(&software[0].args, flag),
                    "{flag}"
                );
            }
        }
        // Without NVENC there is nothing to keep on the GPU.
        let info = video_probe(r#""codec_name":"vp9","pix_fmt":"yuv420p""#);
        let other = " V....D h264_amf             AMD AMF H.264 Encoder\n";
        let attempts = plans(&info, Format::Mkv, other).unwrap();
        assert!(attempts.iter().all(|p| p.decode == Decode::Single));
    }

    #[test]
    fn probe_rejects_invalid_json() {
        assert!(matches!(
            probe(b"{not valid json"),
            Err(FliqError::Media(_))
        ));
    }

    #[test]
    fn hevc_remux_adds_hvc1_tag_and_silent_h264_remuxes() {
        let hevc = Probe {
            duration: 10.0,
            pixels: 0,
            video_codec: Some("hevc".into()),
            audio_codec: Some("aac".into()),
            gpu_decodable: false,
            rate: None,
            hdr: None,
            hd_colors: false,
        };
        let hevc_plans = plans(&hevc, Format::Mp4, "").unwrap();
        assert_eq!(hevc_plans.len(), 1);
        assert!(hevc_plans[0].remux);
        assert!(has_pair(&hevc_plans[0].args, "-c", "copy"));
        assert!(has_pair(&hevc_plans[0].args, "-tag:v", "hvc1"));
        assert!(has_pair(&hevc_plans[0].args, "-f", "mp4"));

        let silent = Probe {
            duration: 5.0,
            pixels: 0,
            video_codec: Some("h264".into()),
            audio_codec: None,
            gpu_decodable: false,
            rate: None,
            hdr: None,
            hd_colors: false,
        };
        let silent_plans = plans(&silent, Format::Mov, "").unwrap();
        assert_eq!(silent_plans.len(), 1);
        assert!(silent_plans[0].remux);
        assert!(silent_plans[0].args.iter().any(|a| a == "-an"));
        assert!(has_pair(&silent_plans[0].args, "-f", "mov"));
    }

    #[test]
    fn incompatible_mp4_orders_available_h264_encoders() {
        let vp9_opus = Probe {
            duration: 30.0,
            pixels: 0,
            video_codec: Some("vp9".into()),
            audio_codec: Some("opus".into()),
            gpu_decodable: false,
            rate: None,
            hdr: None,
            hd_colors: false,
        };

        let all = plans(&vp9_opus, Format::Mp4, FULL_ENCODERS).unwrap();
        let codecs: Vec<&str> = all
            .iter()
            .map(|p| value_after(&p.args, "-c:v").unwrap())
            .collect();
        assert_eq!(
            codecs,
            vec!["h264_nvenc", "h264_qsv", "h264_amf", "libopenh264"]
        );
        for plan in &all {
            assert!(!plan.remux);
            assert!(has_pair(&plan.args, "-c:a", "aac"));
            assert!(has_pair(&plan.args, "-movflags", "+faststart"));
            assert!(has_pair(&plan.args, "-f", "mp4"));
        }

        // H.264 video with non-AAC audio must re-encode rather than remux into MP4.
        let h264_opus = Probe {
            duration: 15.0,
            pixels: 0,
            video_codec: Some("h264".into()),
            audio_codec: Some("opus".into()),
            gpu_decodable: false,
            rate: None,
            hdr: None,
            hd_colors: false,
        };
        let subset = "\
 V....D h264_amf             AMD AMF H.264 Encoder
 V..... libopenh264          OpenH264 H.264
 A....D aac                  AAC
";
        let sub_plans = plans(&h264_opus, Format::Mp4, subset).unwrap();
        let sub_codecs: Vec<&str> = sub_plans
            .iter()
            .map(|p| value_after(&p.args, "-c:v").unwrap())
            .collect();
        assert_eq!(sub_codecs, vec!["h264_amf", "libopenh264"]);
        assert!(sub_plans.iter().all(|p| !p.remux));

        // Missing H.264 encoders returns Media error.
        let no_h264 = " A....D aac                  AAC\n";
        assert!(matches!(
            plans(&vp9_opus, Format::Mp4, no_h264),
            Err(FliqError::Media(_))
        ));
    }

    #[test]
    fn mkv_and_avi_plans_use_correct_muxers_and_audio() {
        let info = probe(H264_AAC_MKV_JSON).unwrap();

        let mkv = plans(&info, Format::Mkv, FULL_ENCODERS).unwrap();
        assert_eq!(mkv.len(), 4);
        assert!(mkv.iter().all(|p| !p.remux));
        assert!(has_pair(&mkv[0].args, "-c:v", "h264_nvenc"));
        assert!(has_pair(&mkv[0].args, "-c:a", "aac"));
        assert!(has_pair(&mkv[0].args, "-f", "matroska"));
        assert!(!mkv[0].args.iter().any(|a| a == "-movflags"));

        let avi = plans(&info, Format::Avi, FULL_ENCODERS).unwrap();
        assert_eq!(avi.len(), 4);
        assert!(has_pair(&avi[0].args, "-c:a", "libmp3lame"));
        assert!(has_pair(&avi[0].args, "-f", "avi"));

        let avi_aac_only = "\
 V..... libopenh264          OpenH264 H.264
 A....D aac                  AAC
";
        let avi_fallback = plans(&info, Format::Avi, avi_aac_only).unwrap();
        assert_eq!(avi_fallback.len(), 1);
        assert!(has_pair(&avi_fallback[0].args, "-c:v", "libopenh264"));
        assert!(has_pair(&avi_fallback[0].args, "-c:a", "aac"));
        assert!(has_pair(&avi_fallback[0].args, "-f", "avi"));
    }

    #[test]
    fn webm_uses_vp9_and_opus() {
        let info = probe(H264_AAC_MKV_JSON).unwrap();
        let webm = plans(&info, Format::Webm, FULL_ENCODERS).unwrap();
        assert_eq!(webm.len(), 1);
        assert!(!webm[0].remux);
        assert!(has_pair(&webm[0].args, "-c:v", "libvpx-vp9"));
        assert!(has_pair(&webm[0].args, "-c:a", "libopus"));
        assert!(has_pair(&webm[0].args, "-f", "webm"));

        let silent = Probe {
            duration: 8.0,
            pixels: 0,
            video_codec: Some("h264".into()),
            audio_codec: None,
            gpu_decodable: false,
            rate: None,
            hdr: None,
            hd_colors: false,
        };
        let vp9_only = " V.S... libvpx-vp9           libvpx VP9\n";
        let silent_webm = plans(&silent, Format::Webm, vp9_only).unwrap();
        assert_eq!(silent_webm.len(), 1);
        assert!(silent_webm[0].args.iter().any(|a| a == "-an"));
        assert!(has_pair(&silent_webm[0].args, "-f", "webm"));
    }

    #[test]
    fn gif_uses_palette_from_first_pass() {
        let info = probe(H264_AAC_MKV_JSON).unwrap();
        let gif = plans(&info, Format::Gif, FULL_ENCODERS).unwrap();
        assert_eq!(gif.len(), 1);
        assert!(!gif[0].remux);
        assert_eq!(
            gif[0]
                .args
                .iter()
                .filter(|a| a.as_str() == "-filter_complex")
                .count(),
            1
        );
        let filter = value_after(&gif[0].args, "-filter_complex").unwrap();
        assert!(filter.contains("fps=15"));
        assert!(filter.contains("min(720,iw)"));
        assert!(filter.contains(":-1"));
        assert!(filter.contains("[1:v]"));
        assert!(filter.contains("paletteuse"));
        assert!(gif[0].args.iter().any(|a| a == "-an"));
        assert!(has_pair(&gif[0].args, "-f", "gif"));

        let audio_only = Probe {
            duration: 10.0,
            pixels: 0,
            video_codec: None,
            audio_codec: Some("mp3".into()),
            gpu_decodable: false,
            rate: None,
            hdr: None,
            hd_colors: false,
        };
        assert!(matches!(
            plans(&audio_only, Format::Gif, FULL_ENCODERS),
            Err(FliqError::Media(_))
        ));
    }

    #[test]
    fn audio_formats_encode_with_expected_codecs_and_muxers() {
        let info = probe(H264_AAC_MKV_JSON).unwrap();

        let cases = [
            (Format::Mp3, "libmp3lame", "mp3"),
            (Format::Flac, "flac", "flac"),
            (Format::Wav, "pcm_s16le", "wav"),
            (Format::M4a, "aac", "ipod"),
            (Format::Ogg, "libvorbis", "ogg"),
        ];

        for (format, codec, muxer) in cases {
            let list = plans(&info, format, FULL_ENCODERS).unwrap();
            assert_eq!(list.len(), 1, "expected single plan for {format:?}");
            assert!(!list[0].remux);
            assert!(list[0].args.iter().any(|a| a == "-vn"));
            assert!(has_pair(&list[0].args, "-c:a", codec));
            assert!(has_pair(&list[0].args, "-f", muxer));
        }

        let silent = Probe {
            duration: 5.0,
            pixels: 0,
            video_codec: Some("h264".into()),
            audio_codec: None,
            gpu_decodable: false,
            rate: None,
            hdr: None,
            hd_colors: false,
        };
        assert!(matches!(
            plans(&silent, Format::Mp3, FULL_ENCODERS),
            Err(FliqError::Media(_))
        ));
        assert!(matches!(
            plans(&info, Format::Ogg, ""),
            Err(FliqError::Media(_))
        ));
    }

    #[test]
    fn rejects_non_media_formats_and_omits_global_or_io_flags() {
        let info = probe(H264_AAC_MKV_JSON).unwrap();
        assert!(matches!(
            plans(&info, Format::Png, FULL_ENCODERS),
            Err(FliqError::Media(_))
        ));

        let forbidden = ["-i", "-y", "-n", "-progress", "-hide_banner", "-loglevel"];
        for format in [
            Format::Mp4,
            Format::Mov,
            Format::Mkv,
            Format::Avi,
            Format::Webm,
            Format::Gif,
            Format::Mp3,
            Format::Flac,
            Format::Wav,
            Format::M4a,
            Format::Ogg,
        ] {
            for plan in plans(&info, format, FULL_ENCODERS).unwrap() {
                for flag in forbidden {
                    assert!(
                        !plan.args.iter().any(|a| a == flag),
                        "plan for {format:?} must not include {flag}"
                    );
                }
            }
        }
    }
}
