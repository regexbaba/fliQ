//! Known picture formats such as 9:16, with the pixels that social platforms
//! ask for, so that the result can be published as it is.
use super::{
    icc,
    image::ImageOptions,
    scale,
    size::{decode_input, encode, fit, static_format, written_as},
};
use crate::{
    error::{FliqError, Result},
    formats::Format,
    output::write_variant,
};
use image::{imageops, DynamicImage, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize, clap::ValueEnum,
)]
pub enum Ratio {
    /// Reels, TikTok, Shorts and stories.
    #[default]
    #[serde(rename = "9:16")]
    #[value(name = "9:16")]
    Story,
    /// Pinterest pins.
    #[serde(rename = "2:3")]
    #[value(name = "2:3")]
    Pin,
    /// The shape of the Instagram profile grid.
    #[serde(rename = "3:4")]
    #[value(name = "3:4")]
    Grid,
    /// The tallest feed post on Instagram and Facebook.
    #[serde(rename = "4:5")]
    #[value(name = "4:5")]
    Feed,
    #[serde(rename = "1:1")]
    #[value(name = "1:1")]
    Square,
    #[serde(rename = "4:3")]
    #[value(name = "4:3")]
    Classic,
    #[serde(rename = "3:2")]
    #[value(name = "3:2")]
    Photo,
    /// YouTube, television and presentations.
    #[serde(rename = "16:9")]
    #[value(name = "16:9")]
    Wide,
}

impl Ratio {
    pub const ALL: [Self; 8] = [
        Self::Story,
        Self::Pin,
        Self::Grid,
        Self::Feed,
        Self::Square,
        Self::Classic,
        Self::Photo,
        Self::Wide,
    ];

    pub fn parts(self) -> (u32, u32) {
        match self {
            Self::Story => (9, 16),
            Self::Pin => (2, 3),
            Self::Grid => (3, 4),
            Self::Feed => (4, 5),
            Self::Square => (1, 1),
            Self::Classic => (4, 3),
            Self::Photo => (3, 2),
            Self::Wide => (16, 9),
        }
    }

    /// The size to publish. All sides are even, as H.264 requires.
    pub fn pixels(self) -> (u32, u32) {
        match self {
            Self::Story => (1080, 1920),
            Self::Pin => (1000, 1500),
            Self::Grid => (1080, 1440),
            Self::Feed => (1080, 1350),
            Self::Square => (1080, 1080),
            Self::Classic => (1440, 1080),
            Self::Photo => (1620, 1080),
            Self::Wide => (1920, 1080),
        }
    }

    /// What the choice adds to the file name. A colon is not allowed there.
    pub(crate) fn suffix(self) -> String {
        let (w, h) = self.parts();
        format!("-{w}x{h}")
    }
}

/// What happens to a picture with another shape.
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Fill {
    /// Fill the frame and cut off what stands out evenly on both sides.
    #[default]
    Crop,
    /// Keep everything, in front of a blurred copy that fills the frame.
    Blur,
    White,
    Black,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Aspect {
    pub ratio: Ratio,
    pub fill: Fill,
    /// Keep the resolution of a picture instead of the size to publish.
    pub full: bool,
}

/// The largest centered part of `w` × `h` with the shape of `to`.
pub(super) fn cover((w, h): (u32, u32), to: (u32, u32)) -> (u32, u32, u32, u32) {
    let (w64, h64) = (u64::from(w), u64::from(h));
    let (a, b) = (u64::from(to.0), u64::from(to.1));
    let round = |n: u64, d: u64| ((n + d / 2) / d).max(1);
    let (cw, ch) = if w64 * b > h64 * a {
        (round(h64 * a, b).min(w64), h64)
    } else {
        (w64, round(w64 * b, a).min(h64))
    };
    let (cw, ch) = (cw as u32, ch as u32);
    ((w - cw) / 2, (h - ch) / 2, cw, ch)
}

/// The largest size with the shape of `from` inside `frame`.
fn inside(from: (u32, u32), frame: (u32, u32)) -> (u32, u32) {
    let (w, h) = (u64::from(from.0), u64::from(from.1));
    let (a, b) = (u64::from(frame.0), u64::from(frame.1));
    let round = |n: u64, d: u64| ((n + d / 2) / d).max(1) as u32;
    if w * b > h * a {
        (frame.0, round(h * a, w).min(frame.1))
    } else {
        (round(w * b, h).min(frame.0), frame.1)
    }
}

/// The frame for a picture that keeps its resolution.
fn full_frame((w, h): (u32, u32), ratio: Ratio, fill: Fill) -> Result<(u32, u32)> {
    let (a, b) = ratio.parts();
    if fill == Fill::Crop {
        let (_, _, w, h) = cover((w, h), (a, b));
        return Ok((w, h));
    }
    let (w, h, a, b) = (u64::from(w), u64::from(h), u64::from(a), u64::from(b));
    let (fw, fh) = if w * b > h * a {
        (w, (w * b).div_ceil(a))
    } else {
        ((h * a).div_ceil(b), h)
    };
    if fw > 65535 || fh > 65535 || fw * fh > 128_000_000 {
        return Err(FliqError::InvalidDimensions);
    }
    Ok((fw as u32, fh as u32))
}

/// The middle of the picture, exactly as large as the frame.
pub(super) fn filled(image: &DynamicImage, to: (u32, u32)) -> Result<DynamicImage> {
    let size = (image.width(), image.height());
    let (x, y, w, h) = cover(size, to);
    if (w, h) == size {
        return scale::exact(image, to.0, to.1);
    }
    if (w, h) == to {
        return Ok(image.crop_imm(x, y, w, h));
    }
    scale::part(image, (x, y, w, h), to.0, to.1)
}

/// The whole picture in the middle of the canvas.
pub(super) fn place(image: DynamicImage, mut canvas: RgbaImage) -> Result<DynamicImage> {
    let size = (image.width(), image.height());
    let frame = canvas.dimensions();
    let (w, h) = inside(size, frame);
    let front = if (w, h) == size {
        image
    } else {
        scale::exact(&image, w, h)?
    }
    .into_rgba8();
    let (x, y) = ((frame.0 - w) / 2, (frame.1 - h) / 2);
    imageops::overlay(&mut canvas, &front, x.into(), y.into());
    Ok(DynamicImage::ImageRgba8(canvas))
}

/// Lay the picture out in the frame. Transparent areas stay when nothing is
/// behind them, and the blurred copy shows `background` there.
fn compose(
    image: DynamicImage,
    frame: (u32, u32),
    fill: Fill,
    background: [u8; 3],
) -> Result<DynamicImage> {
    let size = (image.width(), image.height());
    if fill == Fill::Crop || cover(size, frame) == (0, 0, size.0, size.1) {
        return filled(&image, frame);
    }
    let canvas = match fill {
        Fill::Black => RgbaImage::from_pixel(frame.0, frame.1, Rgba([0, 0, 0, 255])),
        Fill::Blur => {
            // Blurring a small copy looks the same and takes a fraction of the time.
            let shrink = (frame.0.max(frame.1) / 160).max(1);
            let small = ((frame.0 / shrink).max(1), (frame.1 / shrink).max(1));
            let small = opaque(filled(&image, small)?, background).fast_blur(6.0);
            scale::exact(&small, frame.0, frame.1)?.into_rgba8()
        }
        Fill::White | Fill::Crop => {
            RgbaImage::from_pixel(frame.0, frame.1, Rgba([255, 255, 255, 255]))
        }
    };
    place(image, canvas)
}

pub(super) fn opaque(image: DynamicImage, background: [u8; 3]) -> DynamicImage {
    if !image.color().has_alpha() {
        return image;
    }
    DynamicImage::ImageRgb8(super::image::flatten(image.into_rgba8(), background))
}

/// The best quality within `cap` bytes. The size in pixels is part of the
/// request, so only the quality may drop. PNG has none, and a photo in it is
/// replaced by a JPEG when it is too big, unless `strict` rules that out.
pub(super) fn fitted(
    picture: DynamicImage,
    output: Format,
    cap: usize,
    profile: Option<&[u8]>,
    strict: bool,
    background: [u8; 3],
) -> Result<(Format, Vec<u8>)> {
    if let Some(bytes) = fit(&picture, output, cap, profile)? {
        return Ok((output, bytes));
    }
    if output == Format::Png && !strict {
        let picture = DynamicImage::ImageRgb8(opaque(picture, background).into_rgb8());
        if let Some(bytes) = fit(&picture, Format::Jpeg, cap, profile)? {
            return Ok((Format::Jpeg, bytes));
        }
    }
    Err(FliqError::SizeLimit)
}

pub(super) fn transform(path: &Path, aspect: Aspect, opts: &ImageOptions) -> Result<PathBuf> {
    let format = static_format(path)?;
    let cap = match opts.limit_kb {
        Some(kb) if !(1..=1_000_000).contains(&kb) => return Err(FliqError::SizeLimit),
        Some(kb) => Some(kb as usize * 1000),
        None => None,
    };
    let (mut image, profile) = decode_input(path, format)?;
    let size = (image.width(), image.height());
    if size.0 == 0 || size.1 == 0 {
        return Err(FliqError::InvalidDimensions);
    }
    let frame = if aspect.full {
        full_frame(size, aspect.ratio, aspect.fill)?
    } else {
        aspect.ratio.pixels()
    };
    if frame == size
        && written_as(format) == format
        && cap.is_none_or(|cap| path.metadata().is_ok_and(|file| file.len() <= cap as u64))
    {
        return Ok(path.to_owned());
    }
    // Platforms expect sRGB, and most of them drop the profile.
    if let Some(profile) = profile {
        icc::to_srgb(&mut image, &profile);
    }
    let background = match aspect.fill {
        Fill::Black => [0; 3],
        Fill::White => [255; 3],
        Fill::Blur | Fill::Crop => opts.jpeg_background,
    };
    let image = compose(image, frame, aspect.fill, background)?;
    crate::resources::check_cancelled()?;
    let output = written_as(format);
    let ready = |image: DynamicImage, to: Format| match to {
        Format::Jpeg => DynamicImage::ImageRgb8(opaque(image, background).into_rgb8()),
        Format::Webp => DynamicImage::ImageRgba8(image.into_rgba8()),
        // Nothing shows through a filled frame, so PNG needs no alpha channel.
        _ if aspect.fill != Fill::Crop => {
            DynamicImage::ImageRgb8(opaque(image, background).into_rgb8())
        }
        _ => image,
    };
    let suffix = aspect.ratio.suffix();
    let Some(cap) = cap else {
        let quality = if output == Format::Jpeg {
            opts.jpeg_quality
        } else {
            opts.webp_quality
        };
        let image = ready(image, output);
        let bytes = encode(&image, output, quality, opts.webp_lossless, None)?;
        return write_variant(path, output, &suffix, &bytes);
    };
    let (output, bytes) = fitted(ready(image, output), output, cap, None, false, background)?;
    write_variant(path, output, &suffix, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    #[test]
    fn sizes_have_the_shape_of_their_ratio_and_even_sides() {
        for ratio in Ratio::ALL {
            let ((a, b), (w, h)) = (ratio.parts(), ratio.pixels());
            assert_eq!(w * b, h * a, "{ratio:?}");
            assert!(w % 2 == 0 && h % 2 == 0, "{ratio:?}");
            let name = format!("{a}:{b}");
            assert_eq!(serde_json::to_value(ratio).unwrap(), name);
            use clap::ValueEnum;
            assert_eq!(ratio.to_possible_value().unwrap().get_name(), name);
        }
    }

    #[test]
    fn layout_is_centered_and_stays_inside() {
        assert_eq!(cover((1920, 1080), (9, 16)), (656, 0, 608, 1080));
        assert_eq!(cover((1080, 1920), (1, 1)), (0, 420, 1080, 1080));
        assert_eq!(cover((1, 5000), (16, 9)).2, 1);
        assert_eq!(inside((1920, 1080), (1080, 1920)), (1080, 608));
        assert_eq!(inside((1, 60000), (1080, 1920)), (1, 1920));
        assert_eq!(
            full_frame((4000, 3000), Ratio::Square, Fill::White).unwrap(),
            (4000, 4000)
        );
        assert_eq!(
            full_frame((4000, 3000), Ratio::Square, Fill::Crop).unwrap(),
            (3000, 3000)
        );
        assert!(full_frame((40000, 100), Ratio::Story, Fill::Black).is_err());
    }

    #[test]
    fn transparent_areas_take_the_color_of_the_fill() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("logo.png");
        // The hidden color of the transparent half must never come out.
        image::RgbaImage::from_fn(200, 200, |x, _| {
            Rgba(if x < 100 {
                [255, 0, 0, 0]
            } else {
                [10, 20, 200, 255]
            })
        })
        .save(&input)
        .unwrap();
        let color = [16, 32, 48];
        let opts = ImageOptions {
            jpeg_background: color,
            ..Default::default()
        };
        for (fill, expected) in [
            (Fill::White, [255; 3]),
            (Fill::Black, [0; 3]),
            (Fill::Blur, color),
        ] {
            let aspect = Aspect {
                ratio: Ratio::Square,
                fill,
                full: false,
            };
            let made = transform(&input, aspect, &opts).unwrap();
            let image = image::open(&made).unwrap();
            assert!(!image.color().has_alpha(), "{fill:?}");
            let pixel = image.into_rgb8().get_pixel(100, 500).0;
            assert!(
                pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) < 4),
                "{fill:?} {pixel:?}"
            );
        }
        // The blurred bars show the same color as the picture between them.
        let bars = compose(image::open(&input).unwrap(), (200, 400), Fill::Blur, color).unwrap();
        let pixel = bars.into_rgb8().get_pixel(4, 4).0;
        assert!(
            pixel.iter().zip(color).all(|(a, b)| a.abs_diff(b) < 8),
            "{pixel:?}"
        );
    }

    /// A wide picture with a red left, green middle and blue right third.
    fn stripes() -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(300, 100, |x, _| {
            image::Rgb(match x / 100 {
                0 => [255, 0, 0],
                1 => [0, 255, 0],
                _ => [0, 0, 255],
            })
        }))
    }

    #[test]
    fn crop_keeps_the_middle_and_the_others_keep_everything() {
        let near = |a: Rgba<u8>, b: [u8; 3]| a.0.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 12);
        let crop = compose(stripes(), (100, 200), Fill::Crop, [255; 3]).unwrap();
        assert_eq!(crop.dimensions(), (100, 200));
        for (x, y) in [(2, 2), (50, 100), (97, 197)] {
            assert!(near(crop.get_pixel(x, y), [0, 255, 0]));
        }
        for (fill, edge) in [(Fill::White, [255; 3]), (Fill::Black, [0; 3])] {
            let image = compose(stripes(), (300, 600), fill, [255; 3]).unwrap();
            assert!(near(image.get_pixel(150, 5), edge));
            assert!(near(image.get_pixel(20, 300), [255, 0, 0]));
            assert!(near(image.get_pixel(280, 300), [0, 0, 255]));
        }
        let blur = compose(stripes(), (300, 600), Fill::Blur, [255; 3]).unwrap();
        assert!(near(blur.get_pixel(20, 300), [255, 0, 0]));
        // The background is the enlarged middle, not a plain color.
        assert!(near(blur.get_pixel(150, 5), [0, 255, 0]));
    }

    fn saved(dir: &Path, name: &str, image: &DynamicImage) -> PathBuf {
        let path = dir.join(name);
        image.save(&path).unwrap();
        path
    }

    #[test]
    fn files_get_the_size_to_publish_and_ready_ones_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["photo.jpg", "photo.png"] {
            let input = saved(dir.path(), name, &stripes());
            for ratio in Ratio::ALL {
                let aspect = Aspect {
                    ratio,
                    fill: Fill::Blur,
                    full: false,
                };
                let output = transform(&input, aspect, &ImageOptions::default()).unwrap();
                assert_eq!(output.extension(), input.extension());
                assert!(output.to_string_lossy().contains(&ratio.suffix()));
                assert_eq!(image::image_dimensions(&output).unwrap(), ratio.pixels());
                let again = transform(&output, aspect, &ImageOptions::default()).unwrap();
                assert_eq!(again, output);
            }
        }
    }

    #[test]
    fn a_limit_holds_without_changing_the_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let mut seed = 1u32;
        let noise = DynamicImage::ImageRgb8(image::RgbImage::from_fn(400, 400, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(seed >> 24) as u8, (seed >> 16) as u8, (seed >> 8) as u8])
        }));
        let input = saved(dir.path(), "noise.png", &noise);
        let opts = ImageOptions {
            limit_kb: Some(900),
            ..Default::default()
        };
        let aspect = Aspect {
            ratio: Ratio::Square,
            ..Default::default()
        };
        let output = transform(&input, aspect, &opts).unwrap();
        // PNG cannot get there, so the picture becomes a JPEG.
        assert_eq!(output.extension().unwrap(), "jpg");
        assert!(output.metadata().unwrap().len() <= 900_000);
        assert_eq!(image::image_dimensions(&output).unwrap(), (1080, 1080));
        let tiny = ImageOptions {
            limit_kb: Some(5),
            ..Default::default()
        };
        assert!(matches!(
            transform(&input, aspect, &tiny),
            Err(FliqError::SizeLimit)
        ));
    }

    #[test]
    fn crop_keeps_transparency() {
        let dir = tempfile::tempdir().unwrap();
        let clear = DynamicImage::ImageRgba8(RgbaImage::new(64, 32));
        let input = saved(dir.path(), "clear.png", &clear);
        let aspect = |fill| Aspect {
            ratio: Ratio::Square,
            fill,
            full: true,
        };
        let output = transform(&input, aspect(Fill::Crop), &ImageOptions::default()).unwrap();
        assert_eq!(image::open(&output).unwrap().get_pixel(5, 5).0[3], 0);
        let output = transform(&input, aspect(Fill::White), &ImageOptions::default()).unwrap();
        assert_eq!(image::open(&output).unwrap().get_pixel(5, 5).0, [255; 4]);
    }
}
