use super::icc;
use super::image::{decode, ImageOptions};
use crate::{
    error::{FliqError, Result},
    formats::{detect, Format},
    output::write_variant,
};
use image::{
    codecs::{
        jpeg::JpegEncoder,
        png::{PngDecoder, PngEncoder},
        webp::WebPDecoder,
    },
    imageops::FilterType,
    DynamicImage,
};
use std::{
    fmt,
    fs::{self, File},
    io::BufReader,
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

fn encode(
    image: &DynamicImage,
    format: Format,
    quality: u8,
    lossless: bool,
    profile: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match format {
        Format::Jpeg => icc::tagged(JpegEncoder::new_with_quality(&mut bytes, quality), profile)?
            .encode_image(image)?,
        Format::Png => {
            image.write_with_encoder(icc::tagged(PngEncoder::new(&mut bytes), profile)?)?
        }
        Format::Webp => {
            bytes = icc::webp(
                if lossless {
                    super::webp::encode_lossless(image, quality)?
                } else {
                    super::webp::Picture::import(image)?.encode(quality)?
                },
                profile,
            )?;
        }
        _ => return Err(FliqError::UnsupportedFormat),
    }
    Ok(bytes)
}

// Measure actual encoded bytes. Keep a passing candidate even when encoder
// sizes fluctuate between adjacent quality settings.
fn fit(
    image: &DynamicImage,
    format: Format,
    cap: usize,
    profile: Option<&[u8]>,
) -> Result<Option<Vec<u8>>> {
    if format == Format::Png {
        let bytes = encode(image, format, 100, true, profile)?;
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
        let bytes = encode(image, format, q, false, profile)?;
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

#[test]
fn fit_rejects_a_cap_that_only_covers_pixels() {
    let image = DynamicImage::new_rgb8(16, 16);
    let data = moxcms::ColorProfile::new_display_p3().encode().unwrap();
    for format in [Format::Jpeg, Format::Webp, Format::Png] {
        let cap = encode(&image, format, 45, false, None).unwrap().len();
        assert!(fit(&image, format, cap, None).unwrap().is_some());
        assert!(fit(&image, format, cap, Some(&data)).unwrap().is_none());
    }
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
        Format::Jpeg | Format::Png | Format::Webp | Format::Heic => {}
        _ => return Err(FliqError::UnsupportedFormat),
    }
    Ok(format)
}

fn decode_input(path: &Path, format: Format) -> Result<super::image::Decoded> {
    if format == Format::Heic {
        crate::documents::heif::decode(path)
    } else {
        decode(path)
    }
}

#[test]
fn heic_is_accepted_and_fit_skips_within_limit() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![0, 0, 0, 0x18];
    bytes.extend_from_slice(b"ftypheic");
    bytes.extend_from_slice(&[0; 12]);
    for name in ["photo.heic", "photo.heif"] {
        let path = dir.path().join(name);
        fs::write(&path, &bytes).unwrap();
        assert_eq!(static_format(&path).unwrap(), Format::Heic);
        let opts = ImageOptions {
            target_kb: 1,
            ..Default::default()
        };
        assert_eq!(transform(&path, &opts, true).unwrap(), path);
    }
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
    let format = static_format(path)?;
    let (mut image, profile) = decode_input(path, format)?;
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
    crate::output::write_variant_with(path, to, &format!("-{}", suffix(p)), |file| {
        super::image::encode(image, profile.as_deref(), to, &options, file)
    })
}

/// What a profile adds to the file name. The ID of a custom profile means
/// nothing to anyone, so its name is used, without characters that Windows or a
/// command line would trip over.
fn suffix(profile: &crate::profiles::Profile) -> String {
    if !profile.id.starts_with("custom-") {
        return profile.id.clone();
    }
    let allowed = |c: char| match c {
        '_' | '.' | '+' => true,
        // Invisible characters, which could also reverse the text around them.
        '\u{2000}'..='\u{206f}' => false,
        _ if c.is_ascii() => c.is_ascii_alphanumeric(),
        _ => !c.is_whitespace() && !c.is_control(),
    };
    let words: Vec<_> = profile
        .name
        .split(|c| !allowed(c))
        .map(|word| word.trim_end_matches('.'))
        .filter(|word| !word.is_empty())
        .collect();
    if words.is_empty() {
        return profile.id.clone();
    }
    words.join("-")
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
    // Windows cannot write HEIC, so resize and fit write a JPEG copy.
    let output = if format == Format::Heic {
        Format::Jpeg
    } else {
        format
    };
    let (mut image, mut profile) = decode_input(path, format)?;
    // A large profile would leave too little room for the picture.
    if let Some(data) = profile.take_if(|data| limit && data.len() > cap / 4) {
        icc::to_srgb(&mut image, &data);
    }
    let (w, h) = (image.width(), image.height());
    if w == 0 || h == 0 {
        return Err(FliqError::InvalidDimensions);
    }
    let image = match output {
        Format::Webp => DynamicImage::ImageRgba8(image.into_rgba8()),
        Format::Jpeg if image.color().has_alpha() => {
            let rgba = image.into_rgba8();
            DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| {
                image::Rgb(super::image::on_white(rgba.get_pixel(x, y)))
            }))
        }
        Format::Jpeg => DynamicImage::ImageRgb8(image.into_rgb8()),
        _ => image,
    };
    if !limit {
        let (x, y) = opts.resize.dimensions(w, h)?;
        if (x, y) == (w, h) {
            return Ok(path.to_owned());
        }
        let scaled = image.resize_exact(x, y, FilterType::Lanczos3);
        let quality = if output == Format::Jpeg {
            opts.jpeg_quality
        } else {
            opts.webp_quality
        };
        let bytes = encode(
            &scaled,
            output,
            quality,
            opts.webp_lossless,
            profile.as_deref(),
        )?;
        return write_variant(path, output, "-resized", &bytes);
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
        if let Some(bytes) = fit(candidate, output, cap, profile.as_deref())? {
            return write_variant(path, output, "-fitted", &bytes);
        }
        if edge <= 320 {
            return Err(FliqError::SizeLimit);
        }
        edge = (edge / 4 * 3).max(320);
    }
}
