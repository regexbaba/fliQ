use super::{animated, animation, icc};
use crate::{
    error::{FliqError, Result},
    formats::{detect, Format},
    output::write_atomic,
};
use image::{
    codecs::{jpeg::JpegEncoder, png::PngEncoder, tiff::TiffEncoder},
    imageops,
    metadata::Orientation,
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage, Rgba, RgbaImage,
};
use std::{
    fs::File,
    io::{BufRead, BufWriter, Seek, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ImageOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<crate::profiles::Profile>,
    pub resize: super::size::Resize,
    pub performance_mode: crate::config::PerformanceMode,
    pub max_threads: usize,
    pub video_quality: crate::config::VideoQuality,
    pub video_target_kb: u32,
    pub pdf_pages: String,
    pub target_kb: u32,
    pub jpeg_quality: u8,
    #[serde(skip_serializing_if = "is_white")]
    pub jpeg_background: [u8; 3],
    pub webp_quality: u8,
    pub webp_lossless: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect: Option<super::aspect::Aspect>,
    /// A size for this job, instead of the one in Settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sizing: Option<super::exact::Sizing>,
    /// A size limit on top of another action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit_kb: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<crate::secret::Secret>,
    /// Join the files as they were arranged instead of sorting them by name.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_order: bool,
    /// Chosen for this job alone, so running it again keeps these options
    /// instead of the ones in Settings.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub custom: bool,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self {
            profile: None,
            resize: Default::default(),
            performance_mode: Default::default(),
            max_threads: 0,
            video_quality: Default::default(),
            video_target_kb: 25000,
            pdf_pages: "1".into(),
            target_kb: 1000,
            jpeg_quality: 90,
            jpeg_background: [255; 3],
            webp_quality: 85,
            webp_lossless: false,
            aspect: None,
            sizing: None,
            limit_kb: None,
            password: None,
            keep_order: false,
            custom: false,
        }
    }
}

/// Return the original path for a same-format request.
pub fn convert(input: &Path, to: Format, opts: &ImageOptions) -> Result<PathBuf> {
    convert_detected(input, detect(input)?, to, opts).map(|(output, _)| output)
}

/// The output, and whether it holds only the first frame of an animation.
pub(super) fn convert_detected(
    input: &Path,
    source: Format,
    to: Format,
    opts: &ImageOptions,
) -> Result<(PathBuf, bool)> {
    if source.is_video() || source.is_audio() || to.is_video() || to.is_audio() {
        return Err(FliqError::UnsupportedFormat);
    }
    if source == to {
        return Ok((input.to_owned(), false));
    }
    if source == Format::Tiff {
        let pages = super::tiff::pages(input)?;
        let output = if pages.len() == 1 {
            let ((pixels, profile), _) = pages[0].decode(input)?;
            write_atomic(input, to, |file| {
                encode(pixels, profile.as_deref(), to, opts, file)?;
                crate::resources::check_cancelled()
            })?
        } else {
            crate::documents::staged_pages(input, "-pages", |dir| {
                for (index, page) in pages.iter().enumerate() {
                    crate::resources::check_cancelled()?;
                    let ((pixels, profile), _) = page.decode(input)?;
                    let path = dir.join(format!("page-{:03}.{}", index + 1, to.extension()));
                    encode(
                        pixels,
                        profile.as_deref(),
                        to,
                        opts,
                        &mut File::create_new(path)?,
                    )?;
                }
                Ok(())
            })?
        };
        return Ok((output, false));
    }
    let moving = animation::is_animated(input, source);
    if moving && animated::supports(to) {
        match write_atomic(input, to, |file| {
            animated::convert(input, source, to, opts, file)
        }) {
            // A later frame may be damaged, or stored in a way that cannot be
            // read. The first one is still worth keeping, with a warning.
            Err(FliqError::Image(_) | FliqError::InvalidDimensions) => {}
            result => return result.map(|output| (output, false)),
        }
    }
    let (image, profile) = decode(input)?;
    write_atomic(input, to, |file| {
        encode(image, profile.as_deref(), to, opts, file)
    })
    .map(|output| (output, moving))
}

pub(crate) type Decoded = (DynamicImage, Option<Vec<u8>>);

pub(crate) fn decode(input: &Path) -> Result<Decoded> {
    decode_reader(ImageReader::open(input)?)
}

pub(super) fn decode_reader(reader: ImageReader<impl BufRead + Seek>) -> Result<Decoded> {
    Ok(decode_oriented(reader.with_guessed_format()?)?.0)
}

pub(crate) fn decode_oriented(reader: ImageReader<impl BufRead + Seek>) -> Result<(Decoded, bool)> {
    if reader.format() == Some(ImageFormat::Tiff) {
        // ImageReader caps TIFF tag allocations at the decoded pixel size,
        // which can be smaller than the ICC tag even for a valid thumbnail.
        let mut decoder = image::codecs::tiff::TiffDecoder::new(reader.into_inner())?;
        let profile = decoder.icc_profile().ok().flatten().and_then(icc::keep);
        decoder.set_limits(image::Limits::default())?;
        return decode_pixels(decoder, profile);
    }
    let mut decoder = reader.into_decoder()?;
    let profile = decoder.icc_profile().ok().flatten().and_then(icc::keep);
    decode_pixels(decoder, profile)
}

fn decode_pixels(
    mut decoder: impl ImageDecoder,
    profile: Option<Vec<u8>>,
) -> Result<(Decoded, bool)> {
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    let turned = orientation.to_exif() >= 5;
    if turned {
        image = match image {
            DynamicImage::ImageRgb8(buf) => DynamicImage::ImageRgb8(quarter_turn(buf, orientation)),
            DynamicImage::ImageRgba8(buf) => {
                DynamicImage::ImageRgba8(quarter_turn(buf, orientation))
            }
            DynamicImage::ImageRgb16(buf) => {
                DynamicImage::ImageRgb16(quarter_turn(buf, orientation))
            }
            DynamicImage::ImageRgba16(buf) => {
                DynamicImage::ImageRgba16(quarter_turn(buf, orientation))
            }
            mut other => {
                other.apply_orientation(orientation);
                other
            }
        };
    } else {
        image.apply_orientation(orientation);
    }
    Ok(((image, profile), turned))
}

/// Above this size a second copy of the picture takes too much memory.
const TURN_IN_PLACE: usize = 256 * 1024 * 1024;

pub(crate) fn quarter_turn<P>(
    buf: image::ImageBuffer<P, Vec<P::Subpixel>>,
    orientation: Orientation,
) -> image::ImageBuffer<P, Vec<P::Subpixel>>
where
    P: image::Pixel + 'static,
    P::Subpixel: Send + Sync,
{
    if size_of_val(buf.as_raw().as_slice()) > TURN_IN_PLACE {
        return turn_in_place(buf, orientation);
    }
    match P::CHANNEL_COUNT {
        3 => turn_copy::<P, 3>(buf, orientation),
        4 => turn_copy::<P, 4>(buf, orientation),
        _ => turn_in_place(buf, orientation),
    }
}

/// Copies in small squares, which stay in the processor cache, on all threads
/// of the pool. Walking along whole columns would miss the cache every time.
fn turn_copy<P, const N: usize>(
    buf: image::ImageBuffer<P, Vec<P::Subpixel>>,
    orientation: Orientation,
) -> image::ImageBuffer<P, Vec<P::Subpixel>>
where
    P: image::Pixel + 'static,
    P::Subpixel: Send + Sync,
{
    use rayon::prelude::*;
    const SIDE: usize = 32;
    let (w, h) = buf.dimensions();
    let (width, height) = (w as usize, h as usize);
    let space = buf.color_space();
    let mut output = vec![<P::Subpixel as image::Primitive>::DEFAULT_MIN_VALUE; width * height * N];
    let source = buf.as_raw().as_chunks::<N>().0;
    // Which way the rows and the columns of the source run in the result.
    let (up, left) = match orientation {
        Orientation::Rotate90 => (true, false),
        Orientation::Rotate270 => (false, true),
        Orientation::Rotate90FlipH => (false, false),
        Orientation::Rotate270FlipH => (true, true),
        _ => unreachable!(),
    };
    if height > 0 {
        output
            .as_chunks_mut::<N>()
            .0
            .par_chunks_mut(SIDE * height)
            .enumerate()
            .for_each(|(band, rows)| {
                for start in (0..height).step_by(SIDE) {
                    for (i, row) in rows.chunks_exact_mut(height).enumerate() {
                        let line = band * SIDE + i;
                        let x = if left { width - 1 - line } else { line };
                        let end = (start + SIDE).min(height);
                        for (at, pixel) in (start..end).zip(&mut row[start..end]) {
                            let y = if up { height - 1 - at } else { at };
                            *pixel = source[y * width + x];
                        }
                    }
                }
            });
    }
    let mut result =
        image::ImageBuffer::from_raw(h, w, output).expect("rotation preserves pixel count");
    result.set_color_space(space).expect("unchanged RGB space");
    result
}

// Rotate rectangular buffers by following permutation cycles. One bit per
// pixel replaces the full second image needed for an out-of-place transpose.
fn turn_in_place<P: image::Pixel + 'static>(
    mut buf: image::ImageBuffer<P, Vec<P::Subpixel>>,
    orientation: Orientation,
) -> image::ImageBuffer<P, Vec<P::Subpixel>> {
    let (w, h) = buf.dimensions();
    let space = buf.color_space();
    let (width, height) = (w as usize, h as usize);
    let count = width * height;
    let mut seen = vec![0u8; count.div_ceil(8)];
    for start in 0..count {
        if seen[start / 8] & (1 << (start % 8)) != 0 {
            continue;
        }
        let mut current = start;
        let mut pixel = buf[((start % width) as u32, (start / width) as u32)];
        loop {
            seen[current / 8] |= 1 << (current % 8);
            let (x, y) = (current % width, current / width);
            current = match orientation {
                Orientation::Rotate90 => x * height + (height - 1 - y),
                Orientation::Rotate270 => (width - 1 - x) * height + y,
                Orientation::Rotate90FlipH => x * height + y,
                Orientation::Rotate270FlipH => (width - 1 - x) * height + (height - 1 - y),
                _ => unreachable!(),
            };
            std::mem::swap(
                &mut pixel,
                &mut buf[((current % width) as u32, (current / width) as u32)],
            );
            if current == start {
                break;
            }
        }
    }
    let mut result =
        image::ImageBuffer::from_raw(h, w, buf.into_raw()).expect("rotation preserves pixel count");
    result.set_color_space(space).expect("unchanged RGB space");
    result
}

fn is_white(color: &[u8; 3]) -> bool {
    *color == [255; 3]
}

pub(crate) fn on_white(pixel: &Rgba<u8>) -> [u8; 3] {
    let [r, g, b, a] = pixel.0;
    let a = u16::from(a);
    [r, g, b].map(|c| ((u16::from(c) * a + 255 * (255 - a) + 127) / 255) as u8)
}

fn blend(pixel: &Rgba<u8>, background: [u8; 3]) -> [u8; 3] {
    let a = u16::from(pixel[3]);
    std::array::from_fn(|i| {
        let c = u16::from(pixel[i]);
        ((c * a + u16::from(background[i]) * (255 - a) + 127) / 255) as u8
    })
}

pub(super) fn encode_webp(image: DynamicImage, lossless: bool, quality: u8) -> Result<Vec<u8>> {
    let image = match image {
        rgb @ DynamicImage::ImageRgb8(_) => rgb,
        other => DynamicImage::ImageRgba8(other.into_rgba8()),
    };
    if lossless {
        return super::webp::encode_lossless(&image, quality);
    }
    super::webp::Picture::consume(image)?.encode(quality)
}

/// Screenshots, logos and charts repeat the pixel to the left most of the time.
/// Photos rarely do, because of their noise.
fn is_drawing(image: &DynamicImage) -> bool {
    let channels = usize::from(image.color().channel_count());
    let row = image.width() as usize * channels;
    if !matches!(
        image,
        DynamicImage::ImageRgb8(_) | DynamicImage::ImageRgba8(_)
    ) || row == 0
    {
        return false;
    }
    let (mut same, mut all) = (0_u64, 0_u64);
    for line in image.as_bytes().chunks_exact(row).step_by(4) {
        let next = line.chunks_exact(channels).skip(1);
        same += line
            .chunks_exact(channels)
            .zip(next)
            .filter(|(a, b)| a == b)
            .count() as u64;
        all += u64::from(image.width() - 1);
    }
    same * 2 > all
}

/// Lossy WebP blurs text and is often larger than lossless for screenshots.
/// Try both for those and keep the smaller file. The limit is above 4K, since
/// lossless needs several times the memory.
fn encode_smaller_webp(image: DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let image = match image {
        rgb @ DynamicImage::ImageRgb8(_) => rgb,
        other => DynamicImage::ImageRgba8(other.into_rgba8()),
    };
    if !try_lossless(&image) {
        return encode_webp(image, false, quality);
    }
    smaller_drawing(&image, quality)
}

pub(super) fn try_lossless(image: &DynamicImage) -> bool {
    u64::from(image.width()) * u64::from(image.height()) <= 9_000_000 && is_drawing(image)
}

pub(super) fn smaller_drawing(image: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let lossy = super::webp::Picture::import(image)?.encode(quality)?;
    let exact = super::webp::encode_lossless(image, 75)?;
    Ok(if exact.len() <= lossy.len() {
        exact
    } else {
        lossy
    })
}

pub(super) fn flatten(pixels: RgbaImage, background: [u8; 3]) -> RgbImage {
    if is_white(&background) {
        flatten_on_white(pixels)
    } else {
        flatten_with(pixels, |pixel| blend(pixel, background))
    }
}

fn flatten_on_white(pixels: RgbaImage) -> RgbImage {
    flatten_with(pixels, on_white)
}

// Each output pixel ends before the next unread RGBA pixel. Retain the
// allocation so a large render does not need a second full RGB buffer.
fn flatten_with(pixels: RgbaImage, blend: impl Fn(&Rgba<u8>) -> [u8; 3]) -> RgbImage {
    let (w, h) = pixels.dimensions();
    let mut bytes = pixels.into_raw();
    let count = w as usize * h as usize;
    for i in 0..count {
        let offset = i * 4;
        let rgb = blend(&Rgba([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]));
        bytes[i * 3..i * 3 + 3].copy_from_slice(&rgb);
    }
    bytes.truncate(count * 3);
    RgbImage::from_raw(w, h, bytes).expect("three bytes per pixel")
}

// Uncompressed 24-bit BMP has a 14-byte file header and a 40-byte BITMAPINFOHEADER.
fn bmp24_header(width: u32, height: u32) -> Result<[u8; 54]> {
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return Err(FliqError::InvalidDimensions);
    }
    let stride = (u64::from(width) * 3).next_multiple_of(4);
    let size =
        u32::try_from(54 + stride * u64::from(height)).map_err(|_| FliqError::InvalidDimensions)?;
    let mut header = [0; 54];
    header[..2].copy_from_slice(b"BM");
    header[2..6].copy_from_slice(&size.to_le_bytes());
    header[10] = 54; // pixel offset
    header[14] = 40; // DIB length
    header[18..22].copy_from_slice(&width.to_le_bytes());
    header[22..26].copy_from_slice(&height.to_le_bytes());
    header[26] = 1; // planes
    header[28] = 24; // bits per pixel
    header[34..38].copy_from_slice(&(size - 54).to_le_bytes());
    Ok(header)
}

fn write_bmp24(rgb: RgbImage, writer: &mut impl Write) -> Result<()> {
    let (width, height) = rgb.dimensions();
    writer.write_all(&bmp24_header(width, height)?)?;
    let row_len = width as usize * 3;
    let padding = &[0; 3][..row_len.next_multiple_of(4) - row_len];
    // The owned buffer can be consumed in bottom-up BGR order, one write per row.
    let mut pixels = rgb.into_raw();
    for row in pixels[..row_len * height as usize].rchunks_exact_mut(row_len) {
        for pixel in row.as_chunks_mut::<3>().0 {
            pixel.swap(0, 2);
        }
        writer.write_all(row)?;
        if !padding.is_empty() {
            writer.write_all(padding)?;
        }
    }
    Ok(())
}

/// Whether the pixels are stored as they are in a PNG file.
fn is_plain(image: &DynamicImage) -> bool {
    use DynamicImage::*;
    image.width() > 0
        && image.height() > 0
        && matches!(
            image,
            ImageLuma8(_) | ImageLumaA8(_) | ImageRgb8(_) | ImageRgba8(_)
        )
}

/// The same picture as from `PngEncoder`, which would keep the whole compressed
/// file in memory. This one goes to the disk as it grows.
fn write_png(image: &DynamicImage, profile: Option<&[u8]>, file: &mut File) -> Result<()> {
    const CHUNK: usize = 1024 * 1024;
    let color = match image.color() {
        image::ColorType::L8 => png::ColorType::Grayscale,
        image::ColorType::La8 => png::ColorType::GrayscaleAlpha,
        image::ColorType::Rgb8 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    };
    let start = file.stream_position()?;
    let write = |file: &mut File, compression, filter| -> Result<u64> {
        let mut info = png::Info::with_size(image.width(), image.height());
        info.icc_profile = profile.map(Into::into);
        let mut encoder = png::Encoder::with_info(&mut *file, info).map_err(animated::png_error)?;
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(compression);
        encoder.set_filter(filter);
        let mut writer = encoder.write_header().map_err(animated::png_error)?;
        let mut rows = writer
            .stream_writer_with_size(CHUNK)
            .map_err(animated::png_error)?;
        rows.write_all(image.as_bytes())?;
        rows.finish().map_err(animated::png_error)?;
        writer.finish().map_err(animated::png_error)?;
        Ok(file.stream_position()? - start)
    };
    let size = write(file, png::Compression::Fast, png::Filter::Adaptive)?;
    let plain = image.as_bytes().len() as u64 + u64::from(image.height());
    // Noise does not get smaller, and is quicker to open uncompressed.
    if size > plain + plain / 1000 + 4096 + profile.map_or(0, <[u8]>::len) as u64 {
        file.seek(std::io::SeekFrom::Start(start))?;
        file.set_len(start)?;
        write(file, png::Compression::NoCompression, png::Filter::NoFilter)?;
    }
    Ok(())
}

pub(crate) fn encode(
    mut image: DynamicImage,
    profile: Option<&[u8]>,
    to: Format,
    opts: &ImageOptions,
    file: &mut File,
) -> Result<()> {
    let mut writer = BufWriter::new(file);
    if matches!(to, Format::Bmp | Format::Gif | Format::Ico) {
        if let Some(data) = profile {
            icc::to_srgb(&mut image, data);
        }
    }
    match to {
        Format::Jpeg => {
            let rgb = if image.color().has_alpha() {
                flatten(image.into_rgba8(), opts.jpeg_background)
            } else {
                image.into_rgb8()
            };
            icc::tagged(
                JpegEncoder::new_with_quality(&mut writer, opts.jpeg_quality),
                profile,
            )?
            .encode_image(&rgb)?;
        }
        Format::Webp => {
            let bytes = if opts.webp_lossless {
                encode_webp(image, true, opts.webp_quality)?
            } else {
                encode_smaller_webp(image, opts.webp_quality)?
            };
            writer.write_all(&icc::webp(bytes, profile)?)?;
        }
        Format::Ico => write_icon(image, &mut writer)?,
        Format::Png if is_plain(&image) => write_png(&image, profile, writer.get_mut())?,
        Format::Png => {
            image.write_with_encoder(icc::tagged(PngEncoder::new(&mut writer), profile)?)?
        }
        Format::Gif => image.into_rgba8().write_to(&mut writer, ImageFormat::Gif)?,
        Format::Bmp => match image {
            DynamicImage::ImageRgb8(rgb) => write_bmp24(rgb, &mut writer)?,
            other => other.into_rgba8().write_to(&mut writer, ImageFormat::Bmp)?,
        },
        Format::Tiff => {
            let encoder = icc::tagged(TiffEncoder::new(&mut writer), profile)?;
            match image {
                DynamicImage::ImageRgb8(rgb) => rgb.write_with_encoder(encoder)?,
                other => other.into_rgba8().write_with_encoder(encoder)?,
            }
        }
        _ => return Err(FliqError::UnsupportedFormat),
    }
    writer.flush()?;
    Ok(())
}

fn write_icon(image: DynamicImage, writer: impl Write) -> Result<()> {
    use ico::{IconDir, IconDirEntry, IconImage, ResourceType};
    let mut dir = IconDir::new(ResourceType::Icon);
    for size in [16, 32, 48, 256] {
        let mut scaled = super::scale::within(&image, size)?.into_rgba8();
        if size <= 32 {
            let sharp = imageops::unsharpen(&scaled, 0.7, 3);
            for (pixel, detail) in scaled.pixels_mut().zip(sharp.pixels()) {
                for c in 0..3 {
                    pixel[c] = ((3 * u16::from(pixel[c]) + u16::from(detail[c]) + 2) / 4) as u8;
                }
            }
        }
        let mut square = RgbaImage::new(size, size);
        let left = (size - scaled.width()) / 2;
        let top = (size - scaled.height()) / 2;
        imageops::replace(&mut square, &scaled, left.into(), top.into());
        let frame = IconImage::from_rgba_data(size, size, square.into_raw());
        dir.add_entry(if size == 256 {
            IconDirEntry::encode_as_png(&frame)?
        } else {
            IconDirEntry::encode_as_bmp(&frame)?
        });
    }
    dir.write(writer)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bmp24_matches_reference_bytes_for_every_padding_and_row_order() {
        for (width, height) in [(1, 1), (2, 3), (3, 5), (4, 7), (31, 17), (6001, 3)] {
            let rgb = RgbImage::from_fn(width, height, |x, y| image::Rgb([x as u8, y as u8, 213]));
            let mut reference = std::io::Cursor::new(Vec::new());
            rgb.write_to(&mut reference, ImageFormat::Bmp).unwrap();
            let mut bytes = Vec::new();
            write_bmp24(rgb, &mut bytes).unwrap();
            assert_eq!(bytes, reference.into_inner());
        }
    }

    #[test]
    fn bmp24_rejects_invalid_dimensions_and_propagates_short_writes() {
        for (width, height) in [(0, 1), (1, 0), (1, u32::MAX), (u32::MAX, 1), (65536, 65536)] {
            assert!(bmp24_header(width, height).is_err());
        }
        let mut short = [0; 57];
        assert!(write_bmp24(RgbImage::new(1, 1), &mut short.as_mut_slice()).is_err());
    }

    #[test]
    fn bmp_and_tiff_keep_rgb_compact_and_preserve_alpha() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("source.png");
        let rgb = RgbImage::from_fn(31, 17, |x, y| image::Rgb([x as u8, y as u8, 77]));
        let rgba = RgbaImage::from_fn(31, 17, |x, y| Rgba([33, x as u8, 90, (y * 15) as u8]));
        for target in [Format::Bmp, Format::Tiff] {
            for original in [
                DynamicImage::ImageRgb8(rgb.clone()),
                DynamicImage::ImageRgba8(rgba.clone()),
            ] {
                let output = write_atomic(&input, target, |file| {
                    encode(
                        original.clone(),
                        None,
                        target,
                        &ImageOptions::default(),
                        file,
                    )
                })
                .unwrap();
                let result = image::open(output).unwrap();
                assert_eq!(result.color(), original.color(), "{target:?}");
                assert_eq!(result.as_bytes(), original.as_bytes());
            }
        }
    }

    #[test]
    fn png_keeps_pixels_and_profile_and_does_not_grow_noise() {
        let profile = moxcms::ColorProfile::new_display_p3().encode().unwrap();
        let mut seed = 1_u32;
        let noise = RgbImage::from_fn(900, 500, |_, _| {
            image::Rgb([0; 3].map(|_: u8| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed >> 8) as u8
            }))
        });
        let flat = RgbaImage::from_fn(1200, 900, |x, y| Rgba([x as u8, 7, 90, (y / 9) as u8]));
        let flat = DynamicImage::ImageRgba8(flat);
        for image in [
            DynamicImage::ImageLuma8(flat.to_luma8()),
            DynamicImage::ImageLumaA8(flat.to_luma_alpha8()),
            DynamicImage::ImageRgb8(noise.clone()),
            DynamicImage::ImageRgb8(flat.to_rgb8()),
            DynamicImage::ImageRgb16(flat.to_rgb16()),
            flat,
        ] {
            for profile in [None, Some(profile.as_slice())] {
                let mut reference = Vec::new();
                let encoder = icc::tagged(PngEncoder::new(&mut reference), profile).unwrap();
                image.write_with_encoder(encoder).unwrap();
                let mut file = tempfile::NamedTempFile::new().unwrap();
                let options = ImageOptions::default();
                encode(
                    image.clone(),
                    profile,
                    Format::Png,
                    &options,
                    file.as_file_mut(),
                )
                .unwrap();
                let size = file.as_file().metadata().unwrap().len();
                assert!(size <= reference.len() as u64 + 4096, "{:?}", image.color());
                let read = ImageReader::open(file.path()).unwrap();
                let ((pixels, kept), _) =
                    decode_oriented(read.with_guessed_format().unwrap()).unwrap();
                assert!(pixels == image);
                assert_eq!(kept.as_deref(), profile);
            }
        }
    }

    #[test]
    fn quarter_turn_reuses_pixels_and_matches_exif() {
        use Orientation::*;
        for o in [Rotate90, Rotate270, Rotate90FlipH, Rotate270FlipH] {
            for (w, h) in [(1, 9), (7, 5), (6, 6), (14, 17), (70, 45), (33, 96)] {
                let buf = RgbImage::from_fn(w, h, |x, y| image::Rgb([x as u8, y as u8, 42]));
                let ptr = buf.as_ptr();
                let mut expected = DynamicImage::ImageRgb8(buf.clone());
                expected.apply_orientation(o);
                assert_eq!(quarter_turn(buf.clone(), o), expected.to_rgb8());
                let actual = turn_in_place(buf, o);
                assert_eq!(actual.as_ptr(), ptr);
                assert_eq!(actual, expected.to_rgb8());
                let wide = image::RgbaImage::from_fn(w, h, |x, y| {
                    image::Rgba([x as u8, y as u8, 7, (x * y) as u8])
                });
                let mut expected = DynamicImage::ImageRgba8(wide.clone());
                expected.apply_orientation(o);
                assert_eq!(quarter_turn(wide, o), expected.into_rgba8());
            }
        }
    }

    #[test]
    fn opaque_webp_matches_rgba() {
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(31, 17, |x, y| {
            image::Rgb([x as u8, y as u8, 99])
        }));
        for lossless in [true, false] {
            let rgba = DynamicImage::ImageRgba8(image.to_rgba8());
            assert_eq!(
                &*encode_webp(image.clone(), lossless, 82).unwrap(),
                &*encode_webp(rgba, lossless, 82).unwrap()
            );
        }
    }

    #[test]
    fn drawings_become_lossless_webp_only_when_that_is_smaller() {
        let kind = |bytes: &[u8]| bytes[12..16].to_vec();
        // Hard-edged shapes on a plain background, as in a screenshot.
        let drawing = DynamicImage::ImageRgb8(RgbImage::from_fn(400, 300, |x, y| {
            let ink = (x / 20 + y / 12) % 3 == 0 && y % 12 < 7;
            image::Rgb(if ink { [20, 30, 200] } else { [250; 3] })
        }));
        assert!(is_drawing(&drawing));
        let bytes = encode_smaller_webp(drawing.clone(), 85).unwrap();
        assert_eq!(kind(&bytes), b"VP8L");
        assert_eq!(
            image::load_from_memory(&bytes).unwrap().into_rgb8(),
            drawing.clone().into_rgb8()
        );
        assert!(bytes.len() < encode_webp(drawing, false, 85).unwrap().len());
        let mut seed = 7_u32;
        let photo = DynamicImage::ImageRgb8(RgbImage::from_fn(400, 300, |x, y| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let grain = (seed >> 16) % 24;
            image::Rgb([(x / 2 + grain) as u8, (y / 2 + grain) as u8, grain as u8])
        }));
        assert!(!is_drawing(&photo));
        assert_eq!(kind(&encode_smaller_webp(photo, 85).unwrap()), b"VP8 ");
        let dot = DynamicImage::ImageRgb8(RgbImage::new(1, 1));
        assert!(!is_drawing(&dot));
    }

    #[test]
    fn in_place_rgb_reuses_storage_and_matches_reference() {
        let rgba = RgbaImage::from_fn(256, 3, |x, y| Rgba([x as u8, y as u8, 17, x as u8]));
        let expected = RgbImage::from_fn(256, 3, |x, y| image::Rgb(on_white(rgba.get_pixel(x, y))));
        let ptr = rgba.as_ptr();
        let actual = flatten_on_white(rgba);
        assert_eq!(actual.as_ptr(), ptr);
        assert_eq!(actual, expected);
    }

    #[test]
    fn journal_options_and_jpeg_background() {
        let opts: ImageOptions = serde_json::from_str(r#"{"jpeg_quality":81}"#).unwrap();
        assert_eq!(opts.jpeg_background, [255; 3]);
        assert!(serde_json::to_value(&opts)
            .unwrap()
            .get("jpeg_background")
            .is_none());
        let rgba = RgbaImage::from_fn(256, 1, |x, _| Rgba([0, 127, 255, x as u8]));
        let rgb = flatten(rgba.clone(), [200, 127, 55]);
        assert_eq!(rgb.get_pixel(0, 0).0, [200, 127, 55]);
        assert_eq!(rgb.get_pixel(128, 0).0, [100, 127, 155]);
        let mut expected = Vec::new();
        JpegEncoder::new_with_quality(&mut expected, 81)
            .encode_image(&flatten_on_white(rgba.clone()))
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("white.jpg");
        encode(
            rgba.into(),
            None,
            Format::Jpeg,
            &opts,
            &mut File::create(&path).unwrap(),
        )
        .unwrap();
        assert_eq!(std::fs::read(path).unwrap(), expected);
    }

    #[test]
    fn white_background_handles_partial_and_full_opacity() {
        assert_eq!(on_white(&Rgba([10, 20, 30, 0])), [255; 3]);
        assert_eq!(on_white(&Rgba([0, 127, 255, 128])), [127, 191, 255]);
        assert_eq!(on_white(&Rgba([10, 20, 30, 255])), [10, 20, 30]);
    }

    #[test]
    fn conversion_defaults_and_skip() {
        let opts = ImageOptions::default();
        assert_eq!(
            (opts.jpeg_quality, opts.webp_quality, opts.webp_lossless),
            (90, 85, false)
        );
        let input = Path::new("tests/fixtures/sample.png");
        assert_eq!(convert(input, Format::Png, &opts).unwrap(), input);
    }
}
