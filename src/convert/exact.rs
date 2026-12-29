//! The size that the user types for one job, with the format to save it in.
use super::{
    aspect::{cover, filled, fitted, opaque, place},
    icc,
    image::ImageOptions,
    scale,
    size::{decode_input, encode, static_format, written_as},
};
use crate::{
    error::{FliqError, Result},
    formats::Format,
};
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{fmt, path::Path, str::FromStr};

/// Larger results would take more memory than most computers can spare.
const MAX_PIXELS: u64 = 128_000_000;
const MAX_SIDE: u32 = 65535;
/// The WebP format has no room for more.
const MAX_WEBP_SIDE: u32 = 16383;
const MAX_PERCENT: u32 = 400;

/// `1200x800`, or `1200x` and `x800` with the other side in proportion, or `150%`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Exact {
    Percent(u32),
    Width(u32),
    Height(u32),
    Both(u32, u32),
}

impl FromStr for Exact {
    type Err = FliqError;
    fn from_str(text: &str) -> Result<Self> {
        let number = |text: &str, max| {
            text.parse::<u32>()
                .ok()
                .filter(|n| (1..=max).contains(n))
                .ok_or(FliqError::InvalidDimensions)
        };
        if let Some(percent) = text.strip_suffix('%') {
            return Ok(Self::Percent(number(percent, MAX_PERCENT)?));
        }
        let (w, h) = text
            .split_once(['x', 'X', '×'])
            .ok_or(FliqError::InvalidDimensions)?;
        Ok(match (w, h) {
            (w, "") => Self::Width(number(w, MAX_SIDE)?),
            ("", h) => Self::Height(number(h, MAX_SIDE)?),
            (w, h) => Self::Both(number(w, MAX_SIDE)?, number(h, MAX_SIDE)?),
        })
    }
}

impl fmt::Display for Exact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Percent(p) => write!(f, "{p}%"),
            Self::Width(w) => write!(f, "{w}x"),
            Self::Height(h) => write!(f, "x{h}"),
            Self::Both(w, h) => write!(f, "{w}x{h}"),
        }
    }
}

/// What happens when both sides are given and the picture has another shape.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Shape {
    #[default]
    Crop,
    Stretch,
    /// Show it whole on nothing. A JPEG becomes a PNG for this, unless JPEG was
    /// asked for, which uses the JPEG background.
    Transparent,
    /// Show it whole on a color.
    Color([u8; 3]),
    /// Show it whole on its dominant color.
    OwnColor,
}

pub fn parse_color(text: &str) -> Result<[u8; 3]> {
    let hex = text
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .ok_or(FliqError::InvalidAction)?;
    let [_, r, g, b] = hex.to_be_bytes();
    Ok([r, g, b])
}

impl FromStr for Shape {
    type Err = FliqError;
    fn from_str(text: &str) -> Result<Self> {
        Ok(match text {
            "crop" => Self::Crop,
            "stretch" => Self::Stretch,
            "transparent" => Self::Transparent,
            "own-color" => Self::OwnColor,
            _ => Self::Color(parse_color(text)?),
        })
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Crop => f.write_str("crop"),
            Self::Stretch => f.write_str("stretch"),
            Self::Transparent => f.write_str("transparent"),
            Self::OwnColor => f.write_str("own-color"),
            Self::Color([r, g, b]) => write!(f, "#{r:02x}{g:02x}{b:02x}"),
        }
    }
}

macro_rules! as_text {
    ($($kind:ty),*) => {$(
        impl TryFrom<String> for $kind {
            type Error = FliqError;
            fn try_from(text: String) -> Result<Self> {
                text.parse()
            }
        }
        impl From<$kind> for String {
            fn from(value: $kind) -> Self {
                value.to_string()
            }
        }
    )*};
}
as_text!(Exact, Shape);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sizing {
    pub exact: Exact,
    #[serde(default)]
    pub shape: Shape,
    /// The format to save in, or the one of the picture.
    #[serde(default)]
    pub to: Option<Format>,
}

/// The formats that fliQ can save a resized picture in.
pub(crate) fn writable(name: &str) -> Result<Format> {
    Format::from_extension_str(name)
        .filter(|f| matches!(f, Format::Jpeg | Format::Png | Format::Webp))
        .ok_or(FliqError::UnsupportedFormat)
}

impl Sizing {
    /// The size of the result for a picture of `w` × `h`.
    pub(crate) fn frame(&self, (w, h): (u32, u32), output: Format) -> Result<(u32, u32)> {
        if w == 0 || h == 0 {
            return Err(FliqError::InvalidDimensions);
        }
        let part = |side: u32, n: u32, d: u32| {
            let (side, n, d) = (u64::from(side), u64::from(n), u64::from(d));
            ((side * n + d / 2) / d).max(1)
        };
        let (x, y) = match self.exact {
            Exact::Percent(p) => (part(w, p, 100), part(h, p, 100)),
            Exact::Width(x) => (x.into(), part(h, x, w)),
            Exact::Height(y) => (part(w, y, h), y.into()),
            Exact::Both(x, y) => (x.into(), y.into()),
        };
        let side = u64::from(if output == Format::Webp {
            MAX_WEBP_SIDE
        } else {
            MAX_SIDE
        });
        if x > side || y > side || x * y > MAX_PIXELS {
            return Err(FliqError::InvalidDimensions);
        }
        Ok((x as u32, y as u32))
    }

    /// Whether the result may need far more memory than the picture itself.
    pub(crate) fn may_be_large(&self) -> bool {
        match self.exact {
            Exact::Percent(p) => p > 100,
            Exact::Width(side) | Exact::Height(side) => side > 5000,
            Exact::Both(w, h) => w.max(h) > 5000,
        }
    }
}

#[cfg(windows)]
pub(crate) fn picture_color(path: &Path) -> Result<[u8; 3]> {
    let (mut image, profile) = decode_input(path, static_format(path)?)?;
    if let Some(data) = profile {
        icc::to_srgb(&mut image, &data);
    }
    Ok(own_color(&image))
}

/// The color that covers most of the picture. The mean of all pixels would be
/// a dull mix that appears nowhere in it.
fn own_color(image: &DynamicImage) -> [u8; 3] {
    // Sample cell centers so even a large picture needs at most 128 × 128 reads.
    let samples = |side: u32| {
        let n = side.min(128);
        (0..n).map(move |i| (u64::from(2 * i + 1) * u64::from(side) / u64::from(2 * n)) as u32)
    };
    let pixels: Vec<[u8; 3]> = samples(image.height())
        .flat_map(|y| samples(image.width()).map(move |x| image.get_pixel(x, y).0))
        .filter(|pixel| pixel[3] >= 128)
        .map(|[r, g, b, _]| [r, g, b])
        .collect();
    if pixels.is_empty() {
        return [255; 3];
    }
    // Wide groups keep a gradient together. A flat background inside the group
    // is taken as it is, so that no edge shows around the picture.
    let mut group = largest_group(&pixels, 32);
    let flat = largest_group(&group, 4);
    if flat.len() * 2 >= group.len() {
        group = flat;
    }
    let count = group.len() as u32;
    [0, 1, 2].map(|i| {
        let sum: u32 = group.iter().map(|pixel| u32::from(pixel[i])).sum();
        ((sum + count / 2) / count) as u8
    })
}

/// The pixels of the fullest cube with sides of two steps. Cubes overlap by
/// half, so that a border cannot split similar shades.
fn largest_group(pixels: &[[u8; 3]], step: u8) -> Vec<[u8; 3]> {
    let mut counts = std::collections::BTreeMap::new();
    for pixel in pixels {
        let [r, g, b] = pixel.map(|v| v / step);
        for corner in 0..8 {
            let cube = [r + (corner & 1), g + (corner >> 1 & 1), b + (corner >> 2)];
            *counts.entry(cube).or_insert(0u32) += 1;
        }
    }
    let Some((cube, _)) = counts.into_iter().max_by_key(|(_, count)| *count) else {
        return Vec::new();
    };
    let inside =
        |pixel: &&[u8; 3]| (0..3).all(|i| matches!(cube[i].wrapping_sub(pixel[i] / step), 0 | 1));
    pixels.iter().filter(inside).copied().collect()
}

pub(crate) struct Rendered {
    pub format: Format,
    pub size: (u32, u32),
    pub bytes: Vec<u8>,
}

/// The resized picture as a file, or `None` when the file is like that already.
pub(crate) fn render(
    path: &Path,
    sizing: &Sizing,
    opts: &ImageOptions,
) -> Result<Option<Rendered>> {
    let format = static_format(path)?;
    let mut output = match sizing.to {
        Some(to @ (Format::Jpeg | Format::Png | Format::Webp)) => to,
        Some(_) => return Err(FliqError::UnsupportedFormat),
        None => written_as(format),
    };
    let cap = match opts.limit_kb {
        Some(kb) if !(1..=1_000_000).contains(&kb) => return Err(FliqError::SizeLimit),
        Some(kb) => Some(kb as usize * 1000),
        None => None,
    };
    let (mut image, mut profile) = decode_input(path, format)?;
    let size = (image.width(), image.height());
    let frame = sizing.frame(size, output)?;
    if frame == size
        && output == format
        && cap.is_none_or(|cap| path.metadata().is_ok_and(|file| file.len() <= cap as u64))
    {
        return Ok(None);
    }
    let fits =
        !matches!(sizing.exact, Exact::Both(..)) || cover(size, frame) == (0, 0, size.0, size.1);
    let placed = !fits
        && matches!(
            sizing.shape,
            Shape::Color(_) | Shape::OwnColor | Shape::Transparent
        );
    if placed && sizing.shape == Shape::Transparent && sizing.to.is_none() && output == Format::Jpeg
    {
        output = Format::Png;
    }
    // The color is meant as sRGB, and a large profile would leave too little
    // room for the picture.
    if let Some(data) =
        profile.take_if(|data| placed || cap.is_some_and(|cap| data.len() > cap / 4))
    {
        icc::to_srgb(&mut image, &data);
    }
    let shape = match sizing.shape {
        // A PNG over the limit can still become a JPEG.
        Shape::OwnColor if placed || output == Format::Jpeg || cap.is_some() => {
            Shape::Color(own_color(&image))
        }
        shape => shape,
    };
    let background = match shape {
        Shape::Color(color) => color,
        _ => opts.jpeg_background,
    };
    let image = match shape {
        _ if frame == size => image,
        Shape::Crop if !fits => filled(&image, frame)?,
        Shape::Color([r, g, b]) if placed => {
            let canvas = RgbaImage::from_pixel(frame.0, frame.1, Rgba([r, g, b, 255]));
            DynamicImage::ImageRgb8(place(image, canvas)?.into_rgb8())
        }
        Shape::Transparent if placed => place(image, RgbaImage::new(frame.0, frame.1))?,
        _ => {
            let scaled = scale::exact(&image, frame.0, frame.1)?;
            drop(image);
            scaled
        }
    };
    crate::resources::check_cancelled()?;
    let image = match output {
        Format::Jpeg => DynamicImage::ImageRgb8(opaque(image, background).into_rgb8()),
        Format::Webp if image.color().has_alpha() => DynamicImage::ImageRgba8(image.into_rgba8()),
        Format::Webp => DynamicImage::ImageRgb8(image.into_rgb8()),
        _ => image,
    };
    let (format, bytes) = match cap {
        Some(cap) => {
            // A format that was asked for, or transparency, is not given up.
            let strict = sizing.to.is_some() || (placed && sizing.shape == Shape::Transparent);
            fitted(image, output, cap, profile.as_deref(), strict, background)?
        }
        None => {
            let quality = if output == Format::Jpeg {
                opts.jpeg_quality
            } else {
                opts.webp_quality
            };
            let lossless = opts.webp_lossless;
            let bytes = encode(&image, output, quality, lossless, profile.as_deref())?;
            (output, bytes)
        }
    };
    Ok(Some(Rendered {
        format,
        size: frame,
        bytes,
    }))
}

pub(super) fn transform(
    path: &Path,
    sizing: &Sizing,
    opts: &ImageOptions,
) -> Result<std::path::PathBuf> {
    let Some(made) = render(path, sizing, opts)? else {
        return Ok(path.to_owned());
    };
    let suffix = format!("-{}x{}", made.size.0, made.size.1);
    crate::output::write_variant(path, made.format, &suffix, &made.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sizing(exact: &str) -> Sizing {
        Sizing {
            exact: exact.parse().unwrap(),
            shape: Shape::Crop,
            to: None,
        }
    }

    #[test]
    fn values_survive_as_text_and_wrong_ones_are_refused() {
        for text in ["1200x800", "1200x", "x800", "1%", "400%", "65535x1"] {
            assert_eq!(text.parse::<Exact>().unwrap().to_string(), text);
        }
        for text in [
            "", "x", "0x5", "5x0", "0x", "0%", "401%", "65536x", "-5x", "12", "1x2x3", "+%",
        ] {
            assert!(text.parse::<Exact>().is_err(), "{text}");
        }
        for text in ["crop", "stretch", "transparent", "own-color", "#00ff7f"] {
            assert_eq!(text.parse::<Shape>().unwrap().to_string(), text);
        }
        for text in ["", "#fff", "#+1ffff", "00ff7f", "#gggggg", "blur"] {
            assert!(text.parse::<Shape>().is_err(), "{text}");
        }
        assert!(writable("jpeg").is_ok() && writable("gif").is_err());
        let all = Sizing {
            to: Some(Format::Webp),
            shape: Shape::Color([1, 2, 3]),
            ..sizing("x800")
        };
        let json = serde_json::to_string(&all).unwrap();
        assert_eq!(serde_json::from_str::<Sizing>(&json).unwrap(), all);
    }

    #[test]
    fn one_side_or_a_percentage_keeps_the_shape() {
        let frame = |exact: &str, size| sizing(exact).frame(size, Format::Png).unwrap();
        assert_eq!(frame("1200x", (4000, 3000)), (1200, 900));
        assert_eq!(frame("x900", (4000, 3000)), (1200, 900));
        assert_eq!(frame("50%", (301, 201)), (151, 101));
        assert_eq!(frame("200%", (300, 200)), (600, 400));
        assert_eq!(frame("1x", (10, 9000)), (1, 900));
        assert_eq!(frame("1x", (9000, 10)), (1, 1));
        assert_eq!(frame("70x90", (4000, 3000)), (70, 90));
    }

    #[test]
    fn sizes_that_cannot_be_saved_are_refused_before_any_work() {
        assert!(sizing("60000x60000").frame((9, 9), Format::Png).is_err());
        assert!(sizing("400%").frame((8000, 8000), Format::Png).is_err());
        assert!(sizing("60000x").frame((1, 9), Format::Png).is_err());
        assert!(sizing("16384x10").frame((9, 9), Format::Webp).is_err());
        assert!(sizing("16384x10").frame((9, 9), Format::Png).is_ok());
    }

    /// A wide picture with a red left, green middle and blue right third.
    fn stripes(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        image::RgbImage::from_fn(300, 100, |x, _| {
            image::Rgb(match x / 100 {
                0 => [255, 0, 0],
                1 => [0, 255, 0],
                _ => [0, 0, 255],
            })
        })
        .save(&path)
        .unwrap();
        path
    }

    fn two_colors() -> DynamicImage {
        image::RgbImage::from_fn(100, 40, |x, _| {
            image::Rgb(if x < 30 { [240, 20, 10] } else { [12, 80, 200] })
        })
        .into()
    }

    #[test]
    fn own_color_picks_the_larger_group() {
        assert_eq!(own_color(&two_colors()), [12, 80, 200]);
    }

    #[test]
    fn own_color_ignores_transparent_pixels() {
        let mut image = RgbaImage::from_pixel(10, 10, Rgba([255, 0, 0, 0]));
        assert_eq!(own_color(&image.clone().into()), [255; 3]);
        image.put_pixel(0, 0, Rgba([255, 0, 0, 127]));
        image.put_pixel(1, 0, Rgba([255, 0, 0, 127]));
        image.put_pixel(2, 0, Rgba([12, 80, 200, 128]));
        assert_eq!(own_color(&image.into()), [12, 80, 200]);
    }

    #[test]
    fn own_color_keeps_shades_across_a_boundary_together() {
        let image = image::RgbImage::from_fn(10, 1, |x, _| {
            image::Rgb(match x {
                0..=2 => [63, 127, 191],
                3..=5 => [65, 129, 193],
                _ => [255, 0, 0],
            })
        });
        assert_eq!(own_color(&image.into()), [64, 128, 192]);
    }

    #[test]
    fn own_color_prefers_a_gradient_to_a_small_flat_part_and_keeps_white_clean() {
        let sky = image::RgbImage::from_fn(100, 100, |x, y| {
            image::Rgb(if x < 12 {
                [250, 240, 230]
            } else {
                [20 + y as u8 / 2, 90 + y as u8 / 2, 160 + y as u8 / 2]
            })
        });
        let [r, _, b] = own_color(&sky.into());
        assert!(b > r + 100, "{r} {b}");
        // The shadow of a product must not turn its white background gray.
        let product = image::RgbImage::from_fn(100, 100, |x, y| {
            image::Rgb(if y < 60 {
                [255; 3]
            } else {
                [205 + x as u8 / 4; 3]
            })
        });
        assert_eq!(own_color(&product.into()), [255; 3]);
    }

    #[test]
    fn own_color_places_the_whole_picture_on_its_dominant_color() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("wide.png");
        two_colors().save(&input).unwrap();
        let sizing = Sizing {
            shape: Shape::OwnColor,
            ..sizing("100x100")
        };
        let made = render(&input, &sizing, &ImageOptions::default())
            .unwrap()
            .unwrap();
        let image = image::load_from_memory(&made.bytes).unwrap();
        let image = image.as_rgb8().unwrap();
        assert_eq!(image.dimensions(), (100, 100));
        assert_eq!(image.get_pixel(5, 50).0, [240, 20, 10]);
        let corner = image.get_pixel(0, 0).0;
        assert_eq!(corner, [12, 80, 200]);
        #[cfg(windows)]
        assert_eq!(corner, picture_color(&input).unwrap());
    }

    #[test]
    fn own_color_also_fills_a_png_that_becomes_a_jpeg_to_fit() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("noise.png");
        // Noise that PNG cannot shrink, around a large plain blue area.
        let mut seed = 1u32;
        RgbaImage::from_fn(400, 400, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Rgba(match (x, y) {
                (0..=99, _) => [255, 0, 0, 0],
                (100..=299, _) => [12, 80, 200, 255],
                _ => [
                    (seed >> 24) as u8,
                    (seed >> 16) as u8,
                    (seed >> 8) as u8,
                    255,
                ],
            })
        })
        .save(&input)
        .unwrap();
        let sizing = Sizing {
            shape: Shape::OwnColor,
            ..sizing("400x400")
        };
        let opts = ImageOptions {
            limit_kb: Some(90),
            ..Default::default()
        };
        let made = render(&input, &sizing, &opts).unwrap().unwrap();
        assert_eq!(made.format, Format::Jpeg);
        let image = image::load_from_memory(&made.bytes).unwrap().into_rgba8();
        assert!(near(*image.get_pixel(40, 200), [12, 80, 200, 255]));
    }

    fn near(a: Rgba<u8>, b: [u8; 4]) -> bool {
        a.0.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 14)
    }

    #[test]
    fn every_shape_gives_the_exact_size() {
        let dir = tempfile::tempdir().unwrap();
        let input = stripes(dir.path(), "a.png");
        let made = |shape: &str| {
            let sizing = Sizing {
                shape: shape.parse().unwrap(),
                ..sizing("120x120")
            };
            let output = transform(&input, &sizing, &ImageOptions::default()).unwrap();
            let image = image::open(output).unwrap();
            assert_eq!(image.dimensions(), (120, 120), "{shape}");
            image
        };
        let crop = made("crop");
        assert!(near(crop.get_pixel(3, 60), [0, 255, 0, 255]));
        let stretch = made("stretch");
        assert!(near(stretch.get_pixel(5, 5), [255, 0, 0, 255]));
        assert!(near(stretch.get_pixel(115, 115), [0, 0, 255, 255]));
        let color = made("#102030");
        assert!(near(color.get_pixel(60, 5), [16, 32, 48, 255]));
        assert!(near(color.get_pixel(5, 60), [255, 0, 0, 255]));
        let clear = made("transparent");
        assert_eq!(clear.get_pixel(60, 5).0[3], 0);
        assert!(near(clear.get_pixel(5, 60), [255, 0, 0, 255]));
    }

    #[test]
    fn saves_in_the_chosen_format_and_skips_what_is_ready() {
        let dir = tempfile::tempdir().unwrap();
        let opts = ImageOptions::default();
        for name in ["a.png", "a.jpg", "a.webp"] {
            let input = stripes(dir.path(), name);
            let same = transform(&input, &sizing("300x"), &opts).unwrap();
            assert_eq!(same, input);
            for to in [Format::Jpeg, Format::Png, Format::Webp] {
                let sizing = Sizing {
                    to: Some(to),
                    shape: Shape::Transparent,
                    ..sizing("90x90")
                };
                let output = transform(&input, &sizing, &opts).unwrap();
                assert_eq!(crate::formats::detect(&output).unwrap(), to);
                assert_eq!(output.extension().unwrap(), to.extension());
                assert!(output.to_string_lossy().contains("a-90x90"));
                // JPEG shows white where the others are clear.
                let corner = image::open(&output).unwrap().get_pixel(45, 2);
                assert!(
                    if to == Format::Jpeg {
                        near(corner, [255; 4])
                    } else {
                        corner.0[3] < 10
                    },
                    "{corner:?}"
                );
            }
        }
        // Transparency turns a JPEG into a PNG.
        let clear = Sizing {
            shape: Shape::Transparent,
            ..sizing("90x90")
        };
        let output = transform(&dir.path().join("a.jpg"), &clear, &opts).unwrap();
        assert_eq!(output.extension().unwrap(), "png");
        assert_eq!(image::open(output).unwrap().get_pixel(45, 2).0[3], 0);
        // The same size in another format is still work to do.
        let convert = Sizing {
            to: Some(Format::Webp),
            ..sizing("100%")
        };
        let input = dir.path().join("a.png");
        let output = transform(&input, &convert, &opts).unwrap();
        assert_eq!(output.extension().unwrap(), "webp");
    }

    #[test]
    fn a_limit_holds_and_a_chosen_format_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("noise.png");
        let mut seed = 1u32;
        image::RgbImage::from_fn(400, 400, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(seed >> 24) as u8, (seed >> 16) as u8, (seed >> 8) as u8])
        })
        .save(&path)
        .unwrap();
        let opts = ImageOptions {
            limit_kb: Some(150),
            ..Default::default()
        };
        let made = render(&path, &sizing("300x"), &opts).unwrap().unwrap();
        assert_eq!((made.format, made.size), (Format::Jpeg, (300, 300)));
        assert!(made.bytes.len() <= 150_000);
        let png = Sizing {
            to: Some(Format::Png),
            ..sizing("300x")
        };
        let refused = render(&path, &png, &opts);
        assert!(matches!(refused, Err(FliqError::SizeLimit)));
    }
}
