use super::image::{decode, ImageOptions};
use crate::{
    error::{FliqError, Result},
    formats::{detect, Format},
    output::write_variant,
};
use image::{
    codecs::{jpeg::JpegEncoder, png::PngDecoder, webp::WebPDecoder},
    imageops::FilterType,
    DynamicImage, ImageFormat,
};
use std::{
    fmt,
    fs::{self, File},
    io::{BufReader, Cursor},
    path::{Path, PathBuf},
    str::FromStr,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Resize {
    Box(u32, u32),
    Percent(u32),
}

impl Default for Resize {
    fn default() -> Self {
        Self::Box(1920, 1080)
    }
}

impl fmt::Display for Resize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Box(w, h) => write!(f, "{w}x{h}"),
            Self::Percent(p) => write!(f, "{p}%"),
        }
    }
}

impl FromStr for Resize {
    type Err = FliqError;
    fn from_str(s: &str) -> Result<Self> {
        let parse = |v: &str, max| {
            v.parse::<u32>()
                .ok()
                .filter(|n| (1..=max).contains(n))
                .ok_or(FliqError::InvalidDimensions)
        };
        if let Some(p) = s.strip_suffix('%').or_else(|| s.strip_prefix('%')) {
            return Ok(Self::Percent(parse(p, 100)?));
        }
        let (w, h) = s
            .split_once(['x', 'X', '×'])
            .ok_or(FliqError::InvalidDimensions)?;
        Ok(Self::Box(parse(w, 65535)?, parse(h, 65535)?))
    }
}

impl Resize {
    fn dimensions(self, w: u32, h: u32) -> Result<(u32, u32)> {
        let scale = match self {
            Self::Box(x @ 1..=65535, y @ 1..=65535) => {
                (x as f64 / w as f64).min(y as f64 / h as f64).min(1.0)
            }
            Self::Percent(p @ 1..=100) => p as f64 / 100.0,
            _ => return Err(FliqError::InvalidDimensions),
        };
        let scaled = |v: u32| ((v as f64 * scale).round() as u32).max(1);
        Ok((scaled(w), scaled(h)))
    }
}

fn encode(image: &DynamicImage, format: Format, quality: u8, lossless: bool) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match format {
        Format::Jpeg => JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(image)?,
        Format::Png => image.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)?,
        Format::Webp => {
            let rgba = image.as_rgba8().ok_or(FliqError::InvalidDimensions)?;
            let data = webp::Encoder::from_rgba(rgba, rgba.width(), rgba.height())
                .encode_simple(lossless, f32::from(quality))
                .map_err(FliqError::Webp)?;
            bytes.extend_from_slice(&data);
        }
        _ => return Err(FliqError::UnsupportedFormat),
    }
    Ok(bytes)
}

// Measure actual encoded bytes. Keep a passing candidate even when encoder
// sizes fluctuate between adjacent quality settings.
fn fit(image: &DynamicImage, format: Format, cap: usize) -> Result<Option<Vec<u8>>> {
    if format == Format::Png {
        let bytes = encode(image, format, 100, true)?;
        return Ok((bytes.len() <= cap).then_some(bytes));
    }
    let mut low = 45;
    let mut high = 95;
    let mut best = None;
    while low <= high {
        let q = if best.is_none() {
            low
        } else {
            low + (high - low) / 2
        };
        let bytes = encode(image, format, q, false)?;
        if bytes.len() <= cap {
            best = Some(bytes);
            low = q + 1;
        } else if best.is_none() {
            break;
        } else {
            high = q - 1;
        }
    }
    Ok(best)
}

fn static_format(path: &Path) -> Result<Format> {
    let format = detect(path)?;
    let reader = || File::open(path).map(BufReader::new);
    match format {
        Format::Png if PngDecoder::new(reader()?)?.is_apng()? => {
            return Err(FliqError::AnimatedImage)
        }
        Format::Webp if WebPDecoder::new(reader()?)?.has_animation() => {
            return Err(FliqError::AnimatedImage)
        }
        Format::Jpeg | Format::Png | Format::Webp => {}
        _ => return Err(FliqError::UnsupportedFormat),
    }
    Ok(format)
}

#[test]
fn queued_profile_must_match_the_builtin_before_opening_input() {
    let mut web = crate::profiles::all(&[]).next().unwrap();
    web.quality -= 1;
    let opts = ImageOptions {
        profile: Some(web),
        ..Default::default()
    };
    assert!(matches!(
        profile(Path::new("missing.png"), &opts),
        Err(FliqError::InvalidProfile)
    ));
}

pub(super) fn profile(path: &Path, opts: &ImageOptions) -> Result<PathBuf> {
    let p = opts.profile.as_ref().ok_or(FliqError::InvalidProfile)?;
    // Revalidate queued input before using an ID in a filename.
    if !crate::profiles::valid(std::slice::from_ref(p))
        && !crate::profiles::BUILTINS.contains(&(
            p.id.as_str(),
            p.name.as_str(),
            p.format.as_str(),
            p.width,
            p.height,
            p.quality,
        ))
    {
        return Err(FliqError::InvalidProfile);
    }
    let to = Format::from_extension_str(&p.format).ok_or(FliqError::InvalidProfile)?;
    static_format(path)?;
    let mut image = decode(path)?;
    let (w, h) = (image.width(), image.height());
    let (x, y) = Resize::Box(p.width.into(), p.height.into()).dimensions(w, h)?;
    if (x, y) != (w, h) {
        image = image.resize_exact(x, y, FilterType::Lanczos3);
    }
    let options = ImageOptions {
        jpeg_quality: p.quality,
        webp_quality: p.quality,
        webp_lossless: false,
        ..Default::default()
    };
    crate::output::write_variant_with(path, to, &format!("-{}", p.id), |file| {
        super::image::encode(image, to, &options, file)
    })
}

pub(super) fn transform(path: &Path, opts: &ImageOptions, limit: bool) -> Result<PathBuf> {
    let format = static_format(path)?;
    if limit && !(1..=1_000_000).contains(&opts.target_kb) {
        return Err(FliqError::SizeLimit);
    }
    let cap = opts.target_kb as usize * 1000;
    if limit && fs::metadata(path)?.len() <= cap as u64 {
        return Ok(path.to_owned());
    }
    let image = decode(path)?;
    let (w, h) = (image.width(), image.height());
    if w == 0 || h == 0 {
        return Err(FliqError::InvalidDimensions);
    }
    let image = match format {
        Format::Webp => DynamicImage::ImageRgba8(image.into_rgba8()),
        Format::Jpeg => DynamicImage::ImageRgb8(image.into_rgb8()),
        _ => image,
    };
    if !limit {
        let (x, y) = opts.resize.dimensions(w, h)?;
        if (x, y) == (w, h) {
            return Ok(path.to_owned());
        }
        let scaled = image.resize_exact(x, y, FilterType::Lanczos3);
        let quality = if format == Format::Jpeg {
            opts.jpeg_quality
        } else {
            opts.webp_quality
        };
        let bytes = encode(&scaled, format, quality, opts.webp_lossless)?;
        return write_variant(path, format, "-resized", &bytes);
    }
    // Prefer original resolution. Stop at 320px on the long edge, or the
    // original dimensions for smaller inputs. Always resample from the source.
    let mut edge = w.max(h);
    loop {
        let scaled;
        let candidate = if edge == w.max(h) {
            &image
        } else {
            scaled = image.resize(edge, edge, FilterType::Lanczos3);
            &scaled
        };
        if let Some(bytes) = fit(candidate, format, cap)? {
            return write_variant(path, format, "-fitted", &bytes);
        }
        if edge <= 320 {
            return Err(FliqError::SizeLimit);
        }
        edge = (edge / 4 * 3).max(320);
    }
}
