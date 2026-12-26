//! Videos in a known format, encoded the way social platforms ask for them.
use super::{plan::Probe, tone};
use crate::convert::aspect::{Aspect, Fill};

const LABELS: &str = "setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709";

pub(super) struct Frame {
    size: (u32, u32),
    rate: Rate,
    pub(super) filter: String,
    /// Decoding more than 1080p leaves less memory for the encoder.
    large: bool,
}

/// A constant frame rate that every platform accepts.
#[derive(Debug, Clone, PartialEq)]
struct Rate {
    text: String,
    fps: f64,
}

/// Instagram takes 23 to 60 frames per second. Anything else gets close to that.
fn rate(source: Option<&str>) -> Rate {
    let fps = source.and_then(|text| {
        let (n, d) = text.split_once('/').unwrap_or((text, "1"));
        let fps = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
        (fps.is_finite() && fps > 0.0).then_some(fps)
    });
    match (fps, source) {
        (Some(fps), Some(text)) if (23.0..=60.5).contains(&fps) => Rate {
            text: text.to_owned(),
            fps,
        },
        (Some(fps), _) if fps > 60.5 => Rate {
            text: "60".into(),
            fps: 60.0,
        },
        _ => Rate {
            text: "30".into(),
            fps: 30.0,
        },
    }
}

fn filter(aspect: Aspect, (w, h): (u32, u32), hd_colors: bool, hdr: bool) -> String {
    // Players expect the colors of HD video. FFmpeg reads unlabeled video as SD.
    let colors = match (hdr, hd_colors) {
        (true, _) => "",
        (false, true) => ":in_color_matrix=bt709:out_color_matrix=bt709:out_range=tv",
        (false, false) => ":out_color_matrix=bt709:out_range=tv",
    };
    // Anamorphic video is stored narrower than it is shown.
    let start = "scale=w='trunc(iw*sar/2)*2':h=ih,setsar=1";
    // Only pixels that stay go through the table.
    let tone = if hdr {
        format!(
            "format=gbrp10le,lut3d=file={}:interp=tetrahedral,\
             scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,",
            tone::FILE
        )
    } else {
        String::new()
    };
    let cover = format!(
        "scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos{colors},crop={w}:{h}"
    );
    let inside = format!(
        "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos{colors}"
    );
    let pad = |color| {
        format!("{start},{inside},{tone}pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color={color},setsar=1,{LABELS}")
    };
    match aspect.fill {
        Fill::Crop => format!("{start},{cover},{tone}setsar=1,{LABELS}"),
        Fill::White => pad("white"),
        Fill::Black => pad("black"),
        Fill::Blur => {
            // Blurring a small copy looks the same and is many times faster.
            let (sw, sh) = (w / 8 / 2 * 2, h / 8 / 2 * 2);
            format!(
                "{start},{inside},{tone}split[front][back];\
                 [back]scale={sw}:{sh}:force_original_aspect_ratio=increase,crop={sw}:{sh},\
                 gblur=sigma=6,scale={w}:{h}:flags=bicubic,setsar=1[back];\
                 [back][front]overlay=(W-w)/2:(H-h)/2,setsar=1,{LABELS}"
            )
        }
    }
}

impl Frame {
    pub(super) fn new(aspect: Aspect, info: &Probe) -> Self {
        let size = aspect.ratio.pixels();
        Self {
            size,
            rate: rate(info.rate.as_deref()),
            filter: filter(aspect, size, info.hd_colors, info.hdr.is_some()),
            large: info.pixels > 2_100_000,
        }
    }

    pub(super) fn pixels(&self) -> u64 {
        u64::from(self.size.0) * u64::from(self.size.1)
    }

    /// About 10 Mbit/s for 1080p at 30 frames, which the platforms recommend.
    pub(super) fn kbps(&self) -> u64 {
        let bits = self.pixels() as f64 * self.rate.fps * 0.16;
        (bits as u64 / 1000).clamp(2_000, 14_000)
    }

    /// Buffers of x264 that keep the slow preset within the memory limit.
    pub(super) fn x264(&self) -> &'static str {
        if self.large {
            "rc-lookahead=5:ref=3:sliced-threads=1:sync-lookahead=0"
        } else {
            "rc-lookahead=10:ref=3"
        }
    }

    pub(super) fn args(&self) -> Vec<String> {
        // A keyframe every two seconds lets a player start anywhere.
        let keyframes = (self.rate.fps * 2.0).round().to_string();
        [
            "-ar",
            "48000",
            "-ac",
            "2",
            "-r",
            &self.rate.text,
            "-g",
            &keyframes,
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
        ]
        .map(String::from)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{aspect::Ratio, image::ImageOptions};

    #[test]
    fn rates_stay_within_what_platforms_accept() {
        for (source, text) in [
            (Some("30000/1001"), "30000/1001"),
            (Some("25/1"), "25/1"),
            (Some("60/1"), "60/1"),
            (Some("240/1"), "60"),
            (Some("10/1"), "30"),
            (Some("0/0"), "30"),
            (Some("x"), "30"),
            (None, "30"),
        ] {
            assert_eq!(rate(source).text, text, "{source:?}");
        }
    }

    #[test]
    fn bitrate_follows_size_and_rate() {
        let frame = |ratio, rate: &str| {
            let info = Probe {
                duration: 1.0,
                pixels: 1,
                video_codec: None,
                audio_codec: None,
                gpu_decodable: false,
                rate: Some(rate.into()),
                hdr: None,
                hd_colors: false,
            };
            let aspect = Aspect {
                ratio,
                ..Default::default()
            };
            Frame::new(aspect, &info).kbps()
        };
        assert_eq!(frame(Ratio::Story, "30/1"), 9953);
        assert_eq!(frame(Ratio::Story, "60/1"), 14_000);
        assert!(frame(Ratio::Square, "30/1") < frame(Ratio::Story, "30/1"));
    }

    #[test]
    fn colors_become_those_of_hd_video() {
        let of = |fill, hd, tone| {
            let aspect = Aspect {
                fill,
                ..Default::default()
            };
            filter(aspect, (1080, 1920), hd, tone)
        };
        for fill in [Fill::Crop, Fill::Blur, Fill::White, Fill::Black] {
            assert!(!of(fill, false, false).contains("in_color_matrix"));
            assert!(of(fill, true, false).contains("in_color_matrix=bt709"));
            assert!(of(fill, false, false).ends_with(LABELS));
            let mapped = of(fill, true, true);
            assert!(!mapped.contains("in_color_matrix"));
            // On the small frame, which takes less memory and time.
            assert!(mapped.find("lanczos").unwrap() < mapped.find("lut3d").unwrap());
        }
    }

    #[test]
    #[ignore = "requires the pinned video pack installed under LOCALAPPDATA"]
    fn real_videos_are_ready_to_publish() {
        let pack = super::super::manager::get(false).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str, args: &[&str]| {
            let path = dir.path().join(name);
            let status = pack
                .command("ffmpeg.exe")
                .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
                .args(args)
                .arg(&path)
                .status()
                .unwrap();
            assert!(status.success(), "{name}");
            path
        };
        let wide = make(
            "wide.mp4",
            &[
                "testsrc2=size=640x360:rate=120:duration=2",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=22050:duration=2",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
            ],
        );
        // Square pixels only after stretching, and no sound.
        let narrow = make(
            "narrow.mkv",
            &[
                "testsrc2=size=360x480:rate=12:duration=2",
                "-vf",
                "setsar=16/9",
                "-c:v",
                "mpeg4",
            ],
        );
        for (input, audio, fps) in [(&wide, true, 60.0), (&narrow, false, 30.0)] {
            for fill in [Fill::Crop, Fill::Blur, Fill::White, Fill::Black] {
                let aspect = Aspect {
                    ratio: Ratio::Story,
                    fill,
                    full: false,
                };
                let output = super::super::compress::compress(
                    input,
                    &ImageOptions::default(),
                    None,
                    Some(aspect),
                    None,
                )
                .unwrap();
                let info = super::super::probe_input(pack, &output).unwrap();
                assert_eq!(info.pixels, 1080 * 1920);
                assert_eq!(info.video_codec.as_deref(), Some("h264"));
                assert_eq!(info.audio_codec.is_some(), audio);
                assert_eq!(rate(info.rate.as_deref()).fps, fps);
                assert!((info.duration - 2.0).abs() < 0.2);
            }
        }
        // The limit holds together with the format.
        let output = super::super::compress::compress(
            &wide,
            &ImageOptions::default(),
            Some(400),
            Some(Aspect::default()),
            None,
        )
        .unwrap();
        assert!(output.metadata().unwrap().len() <= 400_000);
    }
}
