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
    fit_quality(image, format, cap, profile, HIGHEST)
}

fn fit_quality(
    image: &DynamicImage,
    format: Format,
    cap: usize,
    profile: Option<&[u8]>,
    highest: u8,
) -> Result<Option<Vec<u8>>> {
    if format == Format::Png {
        let bytes = encode(image, format, 100, true, profile)?;
        return Ok((bytes.len() <= cap).then_some(bytes));
    }
    let lowest = LOWEST.min(highest);
    if let Some(mut sample) = Sample::of(image, format, profile) {
        return sample.search(image, cap, profile, (lowest, highest));
    }
    let mut best = encode(image, format, lowest, false, profile)?;
    if best.len() > cap {
        return Ok(None);
    }
    // The best quality lies from `low` up to, but not including, `high`.
    let (mut low, mut high) = (lowest, highest + 1);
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

/// Small tiles from all over a large picture. They show for a fraction of the
/// work which quality to try on the whole picture.
struct Sample {
    tiles: DynamicImage,
    format: Format,
    sizes: [Option<usize>; 101],
    /// Bytes of the file for each byte of the sample, without the profile.
    scale: f64,
    fixed: usize,
}

impl Sample {
    /// Encoders work on blocks of 8 or 16 pixels, so tiles of this size
    /// compress like the same part of the picture.
    const TILE: u32 = 64;
    const STEP: u32 = 256;

    fn of(image: &DynamicImage, format: Format, profile: Option<&[u8]>) -> Option<Self> {
        let (w, h) = (image.width(), image.height());
        if w.min(h) < 4 * Self::STEP || u64::from(w) * u64::from(h) < 2_000_000 {
            return None;
        }
        let tiles = match image {
            DynamicImage::ImageRgb8(image) => Self::tiles(image).into(),
            DynamicImage::ImageRgba8(image) => Self::tiles(image).into(),
            _ => return None,
        };
        let pixels = |image: &DynamicImage| f64::from(image.width()) * f64::from(image.height());
        Some(Self {
            scale: pixels(image) / pixels(&tiles),
            tiles,
            format,
            sizes: [None; 101],
            fixed: profile.map_or(0, <[u8]>::len),
        })
    }

    fn tiles<P: image::Pixel<Subpixel = u8> + 'static>(
        image: &image::ImageBuffer<P, Vec<u8>>,
    ) -> image::ImageBuffer<P, Vec<u8>> {
        let channels = usize::from(P::CHANNEL_COUNT);
        let (tile, step) = (Self::TILE as usize, Self::STEP as usize);
        let (columns, rows) = (
            image.width() as usize / step,
            image.height() as usize / step,
        );
        let stride = image.width() as usize * channels;
        let raw = image.as_raw();
        let mut out = Vec::with_capacity(columns * rows * tile * tile * channels);
        for y in (0..rows).flat_map(|row| (0..tile).map(move |y| row * step + y)) {
            for column in 0..columns {
                let at = y * stride + column * step * channels;
                out.extend_from_slice(&raw[at..at + tile * channels]);
            }
        }
        let (w, h) = ((columns * tile) as u32, (rows * tile) as u32);
        image::ImageBuffer::from_raw(w, h, out).expect("every tile lies inside")
    }

    fn size(&mut self, quality: u8) -> Result<usize> {
        let known = &mut self.sizes[usize::from(quality)];
        if known.is_none() {
            *known = Some(encode(&self.tiles, self.format, quality, false, None)?.len());
        }
        Ok(known.unwrap_or_default().max(1))
    }

    /// The highest quality between `low` and `high`, without either, whose file
    /// probably fits. `low + 1` if none does.
    fn pick(&mut self, low: u8, high: u8, cap: usize) -> Result<u8> {
        let room = cap.saturating_sub(self.fixed) as f64 / self.scale;
        let (mut fits, mut over) = (low + 1, high);
        while over - fits > 1 {
            let q = fits + (over - fits) / 2;
            if self.size(q)? as f64 <= room {
                fits = q;
            } else {
                over = q;
            }
        }
        Ok(fits)
    }

    /// The same result as trying the whole picture at every step: the bytes fit,
    /// and the next higher quality does not.
    fn search(
        &mut self,
        image: &DynamicImage,
        cap: usize,
        profile: Option<&[u8]>,
        (lowest, highest): (u8, u8),
    ) -> Result<Option<Vec<u8>>> {
        let (mut low, mut high) = (lowest - 1, highest + 1);
        let mut best = None;
        let mut tries = 0;
        // Most limits that are out of reach end here, without another try.
        if self.size(lowest)? as f64 * self.scale > cap as f64 * 0.7 {
            let bytes = encode(image, self.format, lowest, false, profile)?;
            if bytes.len() > cap {
                return Ok(None);
            }
            let size = bytes.len().saturating_sub(self.fixed);
            self.scale = size as f64 / self.size(lowest)? as f64;
            (best, low) = (Some(bytes), lowest);
        }
        // How many tries in a row missed in the same direction.
        let (mut below, mut above) = (0, 0);
        while high - low > 1 {
            // The sample is close after one or two tries. If it keeps missing on
            // one side, the steps grow, and halving ends what is left.
            let q = match tries {
                0..6 => {
                    let q = self.pick(low, high, cap)?;
                    let step = |misses: u8| (1 << misses.max(1)) / 2;
                    if below > 1 {
                        q.max((low + step(below)).min(high - 1))
                    } else if above > 1 {
                        q.min(high.saturating_sub(step(above)).max(low + 1))
                    } else {
                        q
                    }
                }
                _ => low + (high - low) / 2,
            };
            tries += 1;
            let bytes = encode(image, self.format, q, false, profile)?;
            let size = bytes.len().saturating_sub(self.fixed);
            self.scale = size as f64 / self.size(q)? as f64;
            if bytes.len() <= cap {
                best = Some(bytes);
                low = q;
                (below, above) = (below + 1, 0);
            } else {
                drop(bytes);
                high = q;
                (below, above) = (0, above + 1);
                // Even the lowest quality is probably far too large.
                if best.is_none() && self.size(lowest)? as f64 * self.scale > cap as f64 * 1.2 {
                    let bytes = encode(image, self.format, lowest, false, profile)?;
                    if bytes.len() > cap {
                        return Ok(None);
                    }
                    (best, low) = (Some(bytes), lowest);
                }
            }
        }
        #[cfg(test)]
        TRIES.set(tries);
        Ok(best)
    }
}

#[cfg(test)]
thread_local!(static TRIES: std::cell::Cell<u8> = const { std::cell::Cell::new(0) });

#[test]
fn a_sample_finds_the_quality_of_a_large_picture_in_few_tries() {
    // Smooth areas, an edge and fine detail in one part only.
    let image = DynamicImage::ImageRgb8(image::RgbImage::from_fn(1800, 1200, |x, y| {
        let noise = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)) >> 7;
        image::Rgb(match (x, y) {
            (0..=700, _) => [(x / 4) as u8, (y / 6) as u8, 90],
            (_, 0..=500) => [(noise % 60) as u8 + 80, (x / 9) as u8, (y / 5) as u8],
            _ => [((x / 16 + y / 16) % 2 * 200) as u8, 40, (x / 8) as u8],
        })
    }));
    let profile = moxcms::ColorProfile::new_display_p3().encode().unwrap();
    for format in [Format::Jpeg, Format::Webp] {
        let size = |q, icc| encode(&image, format, q, false, icc).unwrap().len();
        for (quality, icc) in [(45, None), (62, Some(&profile[..])), (80, None), (95, None)] {
            let cap = size(quality, icc) + 10;
            let found = fit(&image, format, cap, icc).unwrap().unwrap().len();
            assert!(found <= cap);
            assert!(TRIES.get() <= 6, "{format:?} {quality}: {}", TRIES.get());
        }
        assert!(fit(&image, format, size(45, None) - 1, None)
            .unwrap()
            .is_none());
        assert!(fit(&image, format, 5_000, None).unwrap().is_none());
    }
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
fn profile_limits_and_original_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("noise.png");
    let mut seed = 17u32;
    let pixels = image::RgbImage::from_fn(512, 512, |_, _| {
        image::Rgb(std::array::from_fn(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        }))
    });
    pixels.save(&path).unwrap();
    for (format, kb) in [("jpg", 85), ("webp", 90), ("png", 340)] {
        let mut p = crate::profiles::all(&[]).next().unwrap();
        p.id = "custom-blog".into();
        p.format = format.into();
        let run = |p| {
            profile(
                &path,
                &ImageOptions {
                    profile: Some(p),
                    ..Default::default()
                },
            )
        };
        let original = fs::read(run(p.clone()).unwrap()).unwrap();
        let mut reference = tempfile::tempfile().unwrap();
        let opts = ImageOptions {
            jpeg_quality: 80,
            webp_quality: 80,
            ..Default::default()
        };
        super::image::encode(
            pixels.clone().into(),
            None,
            Format::from_extension_str(format).unwrap(),
            &opts,
            &mut reference,
        )
        .unwrap();
        use std::io::{Read, Seek};
        reference.rewind().unwrap();
        let mut bytes = Vec::new();
        reference.read_to_end(&mut bytes).unwrap();
        assert_eq!(original, bytes);
        assert!(original.len() > kb * 1000);
        p.limit_kb = Some(1000);
        let limited = fs::read(run(p.clone()).unwrap()).unwrap();
        if format == "png" {
            // Written in other pieces, with the same pixels.
            let open = |bytes| image::load_from_memory(bytes).unwrap();
            assert!(open(&limited) == open(&original));
        } else {
            assert_eq!(limited, original);
        }
        p.limit_kb = Some(kb as u32);
        let fitted = run(p.clone()).unwrap();
        assert!(fitted.metadata().unwrap().len() <= (kb * 1000) as u64);
        assert!(image::image_dimensions(fitted).unwrap().0 >= 320);
        let before = fs::read_dir(dir.path()).unwrap().count();
        p.limit_kb = Some(1);
        assert!(matches!(run(p), Err(FliqError::SizeLimit)));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), before);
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
        && !crate::profiles::all(&[]).any(|builtin| &builtin == p)
    {
        return Err(FliqError::InvalidProfile);
    }
    let to = Format::from_extension_str(&p.format).ok_or(FliqError::InvalidProfile)?;
    let format = static_format(path)?;
    let (mut image, mut profile) = decode_input(path, format)?;
    let cap = p.limit_kb.map(|kb| kb as usize * 1000);
    if let Some(data) = profile.take_if(|data| cap.is_some_and(|cap| data.len() > cap / 4)) {
        icc::to_srgb(&mut image, &data);
    }
    let (w, h) = (image.width(), image.height());
    let (x, y) = Resize::Box(p.width.into(), p.height.into()).dimensions(w, h)?;
    if (x, y) != (w, h) {
        image = super::scale::exact(&image, x, y)?;
    }
    let suffix = format!("-{}", suffix(p));
    if let Some(cap) = cap {
        let image = match to {
            Format::Jpeg => DynamicImage::ImageRgb8(
                super::aspect::opaque(image, opts.jpeg_background).into_rgb8(),
            ),
            Format::Webp if !matches!(image, DynamicImage::ImageRgb8(_)) => {
                DynamicImage::ImageRgba8(image.into_rgba8())
            }
            _ => image,
        };
        let profile = profile.as_deref();
        let bytes = if to == Format::Webp && super::image::try_lossless(&image) {
            icc::webp(super::image::smaller_drawing(&image, p.quality)?, profile)?
        } else {
            encode(&image, to, p.quality, false, profile)?
        };
        if bytes.len() <= cap {
            return write_variant(path, to, &suffix, &bytes);
        }
        drop(bytes);
        let bytes = fit_dimensions(&image, to, cap, profile, p.quality, true)?;
        return write_variant(path, to, &suffix, &bytes);
    }
    let options = ImageOptions {
        jpeg_background: opts.jpeg_background,
        jpeg_quality: p.quality,
        webp_quality: p.quality,
        webp_lossless: false,
        ..Default::default()
    };
    crate::output::write_variant_with(path, to, &suffix, |file| {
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
        Format::Webp if image.color().has_alpha() => DynamicImage::ImageRgba8(image.into_rgba8()),
        Format::Webp => DynamicImage::ImageRgb8(image.into_rgb8()),
        Format::Jpeg if image.color().has_alpha() => {
            super::aspect::opaque(image, opts.jpeg_background)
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
        drop(image);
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
    let bytes = fit_dimensions(&image, output, cap, profile.as_deref(), HIGHEST, false)?;
    write_variant(path, output, "-fitted", &bytes)
}

fn fit_dimensions(
    image: &DynamicImage,
    output: Format,
    cap: usize,
    profile: Option<&[u8]>,
    quality: u8,
    tried_first: bool,
) -> Result<Vec<u8>> {
    let (w, h) = (image.width(), image.height());
    // Prefer original resolution. Stop at 320px on the long edge, or the
    // original dimensions for smaller inputs. Always resample from the source.
    let mut edge = w.max(h);
    loop {
        let scaled;
        let original = edge == w.max(h);
        let candidate = if original {
            image
        } else {
            scaled = super::scale::within(image, edge)?;
            &scaled
        };
        if !original || !tried_first || (output != Format::Png && quality > LOWEST) {
            let highest = if original && tried_first {
                quality - 1
            } else {
                quality
            };
            if let Some(bytes) = fit_quality(candidate, output, cap, profile, highest)? {
                return Ok(bytes);
            }
        }
        if edge <= 320 {
            return Err(FliqError::SizeLimit);
        }
        edge = (edge / 4 * 3).max(320);
    }
}
