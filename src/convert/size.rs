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

pub(super) fn encode(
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
pub(super) fn fit(
    image: &DynamicImage,
    format: Format,
    cap: usize,
    profile: Option<&[u8]>,
) -> Result<Option<Vec<u8>>> {
    if format == Format::Png {
        let bytes = encode(image, format, 100, true, profile)?;
        return Ok((bytes.len() <= cap).then_some(bytes));
    }
    let mut best = encode(image, format, LOWEST, false, profile)?;
    if best.len() > cap {
        return Ok(None);
    }
    // The best quality lies from `low` up to, but not including, `high`.
    let (mut low, mut high) = (LOWEST, HIGHEST + 1);
    let mut above = None;
    let mut halve = false;
    while high - low > 1 {
        let q = if halve {
            low + (high - low) / 2
        } else {
            guess((low, best.len()), (high, above), cap)
        };
        let width = high - low;
        let bytes = encode(image, format, q, false, profile)?;
        if bytes.len() <= cap {
            best = bytes;
            low = q;
        } else {
            above = Some(bytes.len());
            high = q;
        }
        // A guess that ruled out little is followed by a plain bisection.
        halve = !halve && high - low > width / 2;
    }
    Ok(Some(best))
}

const LOWEST: u8 = 45;
const HIGHEST: u8 = 95;

/// Where the cap probably lies between two qualities. File sizes grow about
/// exponentially with quality, so this finds it in fewer tries than halving.
fn guess(low: (u8, usize), high: (u8, Option<usize>), cap: usize) -> u8 {
    let log = |size: usize| (size.max(1) as f64).ln();
    // From the lowest to the highest quality a photo grows about five times.
    let above = high.1.map_or(log(low.1) + 1.6, log);
    let part = (log(cap) - log(low.1)) / (above - log(low.1)).max(f64::EPSILON);
    let step = (f64::from(high.0 - low.0) * part.clamp(0., 1.)) as u8;
    (low.0 + step).clamp(low.0 + 1, high.0 - 1)
}

#[test]
fn fit_finds_the_highest_quality_that_fits() {
    let image = DynamicImage::ImageRgb8(image::RgbImage::from_fn(96, 64, |x, y| {
        image::Rgb([
            ((x * 37) ^ (y * 11)) as u8,
            (x + y * 2) as u8,
            (x * y) as u8,
        ])
    }));
    for format in [Format::Jpeg, Format::Webp] {
        let sizes: Vec<_> = (LOWEST..=HIGHEST)
            .map(|q| encode(&image, format, q, false, None).unwrap().len())
            .collect();
        for cap in (sizes[0] - 1..sizes[50] + 40).step_by(97) {
            let found = fit(&image, format, cap, None).unwrap().map(|b| b.len());
            // Sizes hardly ever drop as quality rises, but do not have to grow.
            let expected = sizes.iter().rposition(|&size| size <= cap);
            match (found, expected) {
                (None, _) => assert!(sizes[0] > cap),
                (Some(size), Some(at)) => {
                    assert!(
                        size <= cap && size >= sizes[at] * 97 / 100,
                        "{size} {at} {cap}"
                    );
                }
                other => panic!("{other:?}"),
            }
        }
    }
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

pub(super) fn static_format(path: &Path) -> Result<Format> {
    let format = detect(path)?;
    let reader = || File::open(path).map(BufReader::new);
    match format {
        Format::Png if PngDecoder::new(reader()?)?.is_apng()? => {
            return Err(FliqError::AnimatedImage)
        }
        Format::Webp if WebPDecoder::new(reader()?)?.has_animation() => {
            return Err(FliqError::AnimatedImage)
        }
        Format::Jpeg | Format::Png | Format::Webp | Format::Heic | Format::Avif => {}
        _ => return Err(FliqError::UnsupportedFormat),
    }
    Ok(format)
}

/// The size as shown, read without decoding pixels where the format allows it.
#[cfg(windows)]
pub(crate) fn dimensions(path: &Path) -> Option<(u32, u32)> {
    use image::{ImageDecoder, ImageReader};
    match detect(path).ok()? {
        Format::Heic => crate::documents::heif::dimensions(path),
        Format::Avif => super::avif::dimensions(path),
        _ => {
            let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
            let mut decoder = reader.into_decoder().ok()?;
            let (w, h) = decoder.dimensions();
            let turned = decoder.orientation().ok()?.to_exif() >= 5;
            Some(if turned { (h, w) } else { (w, h) })
        }
    }
}

/// fliQ does not write HEIC and AVIF, so edited copies are JPEG.
pub(crate) fn written_as(format: Format) -> Format {
    match format {
        Format::Heic | Format::Avif => Format::Jpeg,
        other => other,
    }
}

pub(super) fn decode_input(path: &Path, format: Format) -> Result<super::image::Decoded> {
    match format {
        Format::Heic => crate::documents::heif::decode(path),
        Format::Avif => super::avif::decode(path),
        _ => decode(path),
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
        image = super::scale::exact(&image, x, y)?;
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
    let output = written_as(format);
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
        let scaled = super::scale::exact(&image, x, y)?;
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
            scaled = super::scale::within(&image, edge)?;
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
