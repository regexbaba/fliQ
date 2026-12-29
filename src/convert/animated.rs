//! Converts between animated GIF, WebP and PNG without losing frames.
//!
//! Frames are decoded, compared and encoded one at a time, so memory follows
//! the size of the canvas and not the length of the animation.
use super::{image::ImageOptions, webp};
use crate::{
    error::{FliqError, Result},
    formats::Format,
};
use image::{
    codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
    metadata::{LoopCount, Orientation},
    AnimationDecoder, DynamicImage, Frames, ImageDecoder, ImageError, Limits, RgbaImage,
};
use std::{
    fs::File,
    io::{BufReader, BufWriter, ErrorKind, Seek, SeekFrom, Write},
    path::Path,
};

// PNG signature (8) + IHDR chunk (4 length + 4 type + 13 data + 4 CRC).
const ACTL_OFFSET: u64 = 8 + 25;

/// Larger canvases keep only their first frame.
const MAX_PIXELS: u64 = 64_000_000;
// Browsers show any frame below 11 ms for this long instead.
const DEFAULT_MS: u32 = 100;

pub(super) fn supports(format: Format) -> bool {
    matches!(format, Format::Gif | Format::Webp | Format::Png)
}

struct Clip {
    frames: Frames<'static>,
    /// Total number of runs, or 0 to repeat forever.
    plays: u32,
    turn: Orientation,
    lenient: bool,
    count: u32,
    /// Microseconds that did not fit into whole milliseconds yet.
    owed: u64,
}

impl Clip {
    fn open(input: &Path, source: Format) -> Result<Self> {
        let file = || File::open(input).map(BufReader::new);
        let runs = |count| match count {
            LoopCount::Infinite => 0,
            LoopCount::Finite(n) => n.get(),
        };
        let (frames, plays, turn, size) = match source {
            Format::Gif => {
                let mut decoder = GifDecoder::new(file()?)?;
                decoder.set_limits(Limits::default())?;
                let size = decoder.dimensions();
                let plays = gif_plays(file()?);
                let turn = Orientation::NoTransforms;
                (decoder.into_frames(), plays, turn, size)
            }
            Format::Png => {
                let mut decoder = PngDecoder::with_limits(file()?, Limits::default())?;
                let (turn, size) = (decoder.orientation()?, decoder.dimensions());
                let decoder = decoder.apng()?;
                let plays = runs(decoder.loop_count());
                (decoder.into_frames(), plays, turn, size)
            }
            Format::Webp => {
                let mut decoder = WebPDecoder::new(file()?)?;
                let (turn, size) = (decoder.orientation()?, decoder.dimensions());
                let plays = runs(decoder.loop_count());
                (decoder.into_frames(), plays, turn, size)
            }
            _ => return Err(FliqError::UnsupportedFormat),
        };
        if u64::from(size.0) * u64::from(size.1) > MAX_PIXELS {
            return Err(FliqError::InvalidDimensions);
        }
        Ok(Self {
            frames,
            plays,
            turn,
            lenient: source == Format::Gif,
            count: 0,
            owed: 0,
        })
    }

    /// The next complete canvas and how long it stays, in milliseconds.
    fn next(&mut self) -> Result<Option<(RgbaImage, u32)>> {
        let frame = match self.frames.next() {
            Some(Ok(frame)) => frame,
            // Many GIF files lack the end marker. Players show what is there.
            Some(Err(ImageError::IoError(e)))
                if self.lenient && self.count > 1 && e.kind() == ErrorKind::UnexpectedEof =>
            {
                return Ok(None);
            }
            Some(Err(error)) => return Err(error.into()),
            None if self.count > 1 => return Ok(None),
            // The header promised more. Let the caller keep the first frame.
            None => return Err(ImageError::IoError(ErrorKind::UnexpectedEof.into()).into()),
        };
        self.count += 1;
        let (ms, parts) = frame.delay().numer_denom_ms();
        let exact = u64::from(ms) * 1000 / u64::from(parts.max(1));
        let ms = if exact < 11_000 {
            DEFAULT_MS
        } else {
            // Carry the rest of delays such as 1/60 s into the next frame.
            let total = exact + self.owed;
            self.owed = total % 1000;
            (total / 1000).min(65_535_000) as u32
        };
        let mut image = frame.into_buffer();
        if self.turn != Orientation::NoTransforms {
            let mut turned = DynamicImage::ImageRgba8(image);
            turned.apply_orientation(self.turn);
            image = turned.into_rgba8();
        }
        Ok(Some((image, ms)))
    }
}

// GIF stores repeats after the first run, and plays once without a count. The
// image crate reports that last case as endless.
fn gif_plays(file: BufReader<File>) -> u32 {
    let Ok(mut decoder) = gif::Decoder::new(file) else {
        return 0;
    };
    // The count sits between the header and the first frame.
    let _ = decoder.next_frame_info();
    match decoder.repeat() {
        gif::Repeat::Infinite => 0,
        gif::Repeat::Finite(repeats) => u32::from(repeats) + 1,
    }
}

pub(super) fn convert(
    input: &Path,
    source: Format,
    to: Format,
    opts: &ImageOptions,
    file: &mut File,
) -> Result<()> {
    let clip = Clip::open(input, source)?;
    let mut writer = BufWriter::new(file);
    match to {
        Format::Webp => write_webp(clip, opts, &mut writer)?,
        Format::Gif => write_gif(clip, &mut writer)?,
        Format::Png => write_png(clip, &mut writer)?,
        _ => return Err(FliqError::UnsupportedFormat),
    }
    writer.flush()?;
    Ok(())
}

fn write_webp(mut clip: Clip, opts: &ImageOptions, writer: &mut impl Write) -> Result<()> {
    let mut encoder: Option<webp::Animation> = None;
    let mut at = 0i32;
    while let Some((image, ms)) = clip.next()? {
        let encoder = match &mut encoder {
            Some(encoder) => encoder,
            empty => empty.insert(webp::Animation::new(
                image.dimensions(),
                clip.plays,
                opts.webp_lossless,
                opts.webp_quality,
            )?),
        };
        encoder.add(&image, at)?;
        // WebP stores a duration in 24 bits.
        at = at.saturating_add(ms.min(0xff_fffe) as i32);
    }
    let encoder = encoder.ok_or(FliqError::InvalidDimensions)?;
    encoder.finish(at, |data| Ok(writer.write_all(data)?))
}

/// The smallest rectangle (x, y, width, height) that holds every difference.
fn changes(before: &RgbaImage, after: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let row_bytes = after.width() as usize * 4;
    let rows = || {
        before
            .chunks_exact(row_bytes)
            .zip(after.chunks_exact(row_bytes))
    };
    let top = rows().position(|(a, b)| a != b)?;
    let bottom = rows().rposition(|(a, b)| a != b)?;
    let (mut left, mut right) = (after.width() as usize, 0);
    for (a, b) in rows().skip(top).take(bottom - top + 1) {
        let mut pixels = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
        if let Some(first) = pixels.position(|(a, b)| a != b) {
            left = left.min(first);
            let last = pixels.rposition(|(a, b)| a != b);
            right = right.max(last.map_or(first, |last| first + 1 + last));
        }
    }
    Some((
        left as u32,
        top as u32,
        (right - left + 1) as u32,
        (bottom - top + 1) as u32,
    ))
}

pub(super) fn png_error(error: png::EncodingError) -> FliqError {
    match error {
        png::EncodingError::IoError(error) => error.into(),
        other => encoding(image::ImageFormat::Png, other),
    }
}

fn gif_error(error: gif::EncodingError) -> FliqError {
    match error {
        gif::EncodingError::Io(error) => error.into(),
        other => encoding(image::ImageFormat::Gif, other),
    }
}

fn encoding(
    format: image::ImageFormat,
    error: impl std::error::Error + Send + Sync + 'static,
) -> FliqError {
    ImageError::Encoding(image::error::EncodingError::new(format.into(), error)).into()
}

fn write_png(mut clip: Clip, writer: &mut (impl Write + Seek)) -> Result<()> {
    let Some((mut canvas, ms)) = clip.next()? else {
        return Err(FliqError::InvalidDimensions);
    };
    let start = writer.stream_position()?;
    let (width, height) = canvas.dimensions();
    let delay = |ms: u32| match u16::try_from(ms) {
        Ok(ms) => (ms, 1000),
        Err(_) => match u16::try_from(ms / 10) {
            Ok(hundredths) => (hundredths, 100),
            Err(_) => ((ms / 1000).min(65_535) as u16, 1),
        },
    };
    let plays = clip.plays;
    let mut encoder = png::Encoder::new(&mut *writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // PNG states the frame count before the frames. A placeholder keeps the
    // png crate emitting fcTL chunks (sequence validation is off by default).
    encoder.set_animated(u32::MAX, plays).map_err(png_error)?;
    let (num, den) = delay(ms);
    encoder.set_frame_delay(num, den).map_err(png_error)?;
    // Every rectangle replaces what was there, transparent pixels included.
    encoder
        .set_blend_op(png::BlendOp::Source)
        .map_err(png_error)?;
    encoder
        .set_dispose_op(png::DisposeOp::None)
        .map_err(png_error)?;
    let mut png_writer = encoder.write_header().map_err(png_error)?;
    png_writer.write_image_data(&canvas).map_err(png_error)?;
    while let Some((image, ms)) = clip.next()? {
        let (x, y, w, h) = changes(&canvas, &image).unwrap_or((0, 0, 1, 1));
        let cropped = ((x, y, w, h) != (0, 0, width, height))
            .then(|| image::imageops::crop_imm(&image, x, y, w, h).to_image());
        let part: &[u8] = cropped.as_ref().unwrap_or(&image).as_raw();
        let (num, den) = delay(ms);
        // Each setter checks the rectangle against the one before it.
        png_writer
            .set_frame_position(0, 0)
            .and_then(|()| png_writer.set_frame_dimension(w, h))
            .and_then(|()| png_writer.set_frame_position(x, y))
            .and_then(|()| png_writer.set_frame_delay(num, den))
            .and_then(|()| png_writer.write_image_data(part))
            .map_err(png_error)?;
        canvas = image;
    }
    png_writer.finish().map_err(png_error)?;
    let mut patch = [0u8; 12];
    patch[..4].copy_from_slice(&clip.count.to_be_bytes());
    patch[4..8].copy_from_slice(&plays.to_be_bytes());
    let mut crc = flate2::Crc::new();
    crc.update(b"acTL");
    crc.update(&patch[..8]);
    patch[8..].copy_from_slice(&crc.sum().to_be_bytes());
    writer.seek(SeekFrom::Start(start + ACTL_OFFSET + 8))?;
    writer.write_all(&patch)?;
    writer.seek(SeekFrom::End(0))?;
    Ok(())
}

/// GIF pixels are either opaque or fully transparent.
fn threshold(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        if pixel[3] < 128 {
            pixel.0 = [0; 4];
        } else {
            pixel[3] = 255;
        }
    }
}

fn write_gif(mut clip: Clip, writer: &mut impl Write) -> Result<()> {
    let Some((mut image, mut ms)) = clip.next()? else {
        return Err(FliqError::InvalidDimensions);
    };
    threshold(&mut image);
    let (width, height) = image.dimensions();
    let size = |side| u16::try_from(side).map_err(|_| FliqError::InvalidDimensions);
    let mut encoder =
        gif::Encoder::new(writer, size(width)?, size(height)?, &[]).map_err(gif_error)?;
    match clip.plays {
        0 => encoder.set_repeat(gif::Repeat::Infinite),
        // Without a count, GIF plays once.
        1 => Ok(()),
        plays => {
            let repeats = (plays - 1).min(65_535) as u16;
            encoder.set_repeat(gif::Repeat::Finite(repeats))
        }
    }
    .map_err(gif_error)?;
    // What the viewer sees before the current frame is drawn.
    let mut canvas = RgbaImage::new(width, height);
    // GIF counts in hundredths. Carry the remainder so that long animations
    // keep their total length.
    let (mut elapsed, mut written) = (0u64, 0u64);
    loop {
        let mut next = clip.next()?;
        if let Some((next, _)) = &mut next {
            threshold(next);
        }
        // Drawing can only add pixels. If the next frame has to remove any,
        // this one covers the whole canvas and clears it on the way out.
        let clear = next.as_ref().is_some_and(|(next, _)| {
            let mut pairs = image.pixels().zip(next.pixels());
            pairs.any(|(now, next)| now[3] > next[3])
        });
        let area = if clear {
            (0, 0, width, height)
        } else {
            changes(&canvas, &image).unwrap_or((0, 0, 1, 1))
        };
        elapsed += u64::from(ms);
        let delay = ((elapsed + 5) / 10)
            .saturating_sub(written)
            .clamp(2, 65_535);
        written += delay;
        if delay == 65_535 {
            // The part above the GIF maximum must not slow down the next frame.
            elapsed = written * 10;
        }
        let mut frame = gif_frame(&canvas, &image, area);
        frame.delay = delay as u16;
        frame.dispose = if clear {
            gif::DisposalMethod::Background
        } else {
            gif::DisposalMethod::Keep
        };
        encoder.write_frame(&frame).map_err(gif_error)?;
        let Some((following, delay)) = next else {
            break;
        };
        canvas = if clear {
            RgbaImage::new(width, height)
        } else {
            image
        };
        (image, ms) = (following, delay);
    }
    Ok(())
}

/// Index 0 is transparent. It also stands for pixels that did not change.
fn gif_frame(
    canvas: &RgbaImage,
    image: &RgbaImage,
    (x, y, width, height): (u32, u32, u32, u32),
) -> gif::Frame<'static> {
    let changed = |px: u32, py: u32| {
        let (old, new) = (canvas.get_pixel(px, py), image.get_pixel(px, py));
        (old != new).then_some(new.0)
    };
    let area = (y..y + height).flat_map(move |py| (x..x + width).map(move |px| (px, py)));
    let mut exact = std::collections::HashMap::new();
    let mut seen = [[0u8; 4]; 255];
    let mut palette = vec![0; 3];
    let mut buffer = Vec::with_capacity(width as usize * height as usize);
    let mut pixels = Vec::new();
    let mut fits = true;
    for (px, py) in area {
        let Some(color) = changed(px, py) else {
            buffer.push(0);
            continue;
        };
        if fits {
            if let Some(&index) = exact.get(&color) {
                buffer.push(index);
                continue;
            }
            if exact.len() < 255 {
                let index = exact.len() as u8 + 1;
                seen[exact.len()] = color;
                exact.insert(color, index);
                palette.extend_from_slice(&color[..3]);
                buffer.push(index);
                continue;
            }
            fits = false;
            for &index in &buffer {
                if index != 0 {
                    pixels.extend_from_slice(&seen[usize::from(index) - 1]);
                }
            }
        }
        buffer.push(1);
        pixels.extend_from_slice(&color);
    }
    if !fits {
        // Small frames have too few pixels to learn from a sample.
        let sample = (pixels.len() / 80_000).clamp(1, 10) as i32;
        let colors = color_quant::NeuQuant::new(sample, 255, &pixels);
        palette.truncate(3);
        palette.extend(colors.color_map_rgb());
        // Neighbors often repeat, and a lookup is far slower than a compare.
        let mut last = ([0; 4], 0);
        let mut next_color = pixels.as_chunks::<4>().0.iter();
        for slot in &mut buffer {
            if *slot == 0 {
                continue;
            }
            let color = *next_color.next().expect("one color per changed pixel");
            if last.0 != color {
                last = (color, colors.index_of(&color) as u8 + 1);
            }
            *slot = last.1;
        }
    }
    gif::Frame {
        left: x as u16,
        top: y as u16,
        width: width as u16,
        height: height as u16,
        transparent: Some(0),
        palette: Some(palette),
        buffer: buffer.into(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn changes_find_the_tightest_rectangle() {
        let before = RgbaImage::new(9, 7);
        assert_eq!(changes(&before, &before), None);
        for (points, expected) in [
            (vec![(0, 0)], (0, 0, 1, 1)),
            (vec![(8, 6)], (8, 6, 1, 1)),
            (vec![(2, 3), (6, 3)], (2, 3, 5, 1)),
            (vec![(5, 1), (3, 4), (4, 5)], (3, 1, 3, 5)),
        ] {
            let mut after = before.clone();
            for (x, y) in points {
                after.put_pixel(x, y, Rgba([1, 0, 0, 0]));
            }
            assert_eq!(changes(&before, &after), Some(expected));
        }
    }

    #[test]
    fn a_gif_frame_keeps_exact_colors_and_marks_what_did_not_change() {
        let canvas = RgbaImage::from_pixel(4, 1, Rgba([9, 9, 9, 255]));
        let mut image = canvas.clone();
        image.put_pixel(1, 0, Rgba([1, 2, 3, 255]));
        image.put_pixel(3, 0, Rgba([7, 8, 9, 255]));
        let frame = gif_frame(&canvas, &image, (1, 0, 3, 1));
        assert_eq!(
            (frame.left, frame.width, frame.transparent),
            (1, 3, Some(0))
        );
        assert_eq!(&*frame.buffer, [1, 0, 2]);
        assert_eq!(frame.palette.unwrap(), [0, 0, 0, 1, 2, 3, 7, 8, 9]);
    }

    #[test]
    fn many_colors_never_turn_an_opaque_pixel_transparent() {
        let image = RgbaImage::from_fn(64, 64, |x, y| {
            Rgba([(x * 4) as u8, (y * 4) as u8, (x + y) as u8, 255])
        });
        let frame = gif_frame(&RgbaImage::new(64, 64), &image, (0, 0, 64, 64));
        assert!(frame.buffer.iter().all(|&index| index != 0));
        let palette = frame.palette.unwrap();
        assert_eq!(palette.len(), 768);
        let error: u64 = frame
            .buffer
            .iter()
            .zip(image.pixels())
            .map(|(&index, pixel)| {
                let color = &palette[usize::from(index) * 3..][..3];
                let gap = |c: usize| u64::from(color[c].abs_diff(pixel[c]));
                gap(0) + gap(1) + gap(2)
            })
            .sum();
        assert!(error / (64 * 64 * 3) < 8, "{error}");
    }

    fn write_test_gif(path: &Path, frames: &[Vec<u8>], repeats: u16) {
        let palette = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];
        let file = File::create(path).unwrap();
        let mut encoder = gif::Encoder::new(file, 4, 4, &palette).unwrap();
        encoder.set_repeat(gif::Repeat::Finite(repeats)).unwrap();
        for pixels in frames {
            let frame = gif::Frame {
                width: 4,
                height: 4,
                delay: 5,
                buffer: pixels.clone().into(),
                ..Default::default()
            };
            encoder.write_frame(&frame).unwrap();
        }
    }

    #[test]
    fn gif_to_png_patches_actl_count_and_crc() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.gif");
        let output = dir.path().join("clip.png");
        let mut partial = vec![1; 16];
        partial[2 * 4 + 1] = 2;
        write_test_gif(&input, &[vec![1; 16], partial, vec![3; 16]], 2);

        let mut file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&output)
            .unwrap();
        convert(
            &input,
            Format::Gif,
            Format::Png,
            &ImageOptions::default(),
            &mut file,
        )
        .unwrap();
        let pos = file.stream_position().unwrap();
        let bytes = std::fs::read(&output).unwrap();
        assert_eq!(pos, bytes.len() as u64);

        let actl = &bytes[ACTL_OFFSET as usize..ACTL_OFFSET as usize + 20];
        assert_eq!(&actl[..4], &8u32.to_be_bytes());
        assert_eq!(&actl[4..8], b"acTL");
        assert_eq!(&actl[8..12], &3u32.to_be_bytes());
        assert_eq!(&actl[12..16], &3u32.to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(&actl[4..16]);
        assert_eq!(&actl[16..20], &crc.sum().to_be_bytes());

        let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
            .read_info()
            .unwrap();
        let info = reader.info().animation_control().unwrap();
        assert_eq!((info.num_frames, info.num_plays), (3, 3));
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        for (size, offset, color) in [
            ((4, 4), (0, 0), [255, 0, 0, 255]),
            ((1, 1), (1, 2), [0, 255, 0, 255]),
            ((4, 4), (0, 0), [0, 0, 255, 255]),
        ] {
            let out = reader.next_frame(&mut buf).unwrap();
            let fc = reader.info().frame_control().unwrap();
            assert_eq!(
                ((out.width, out.height), (fc.x_offset, fc.y_offset)),
                (size, offset)
            );
            let len = out.buffer_size();
            assert!(buf[..len].as_chunks::<4>().0.iter().all(|&p| p == color));
        }
        reader.finish().unwrap();
    }

    #[test]
    fn one_frame_short_gif_fails_without_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("short.gif");
        write_test_gif(&input, &[vec![1; 16]], 0);

        let result = crate::output::write_atomic(&input, Format::Png, |file| {
            convert(
                &input,
                Format::Gif,
                Format::Png,
                &ImageOptions::default(),
                file,
            )
        });
        assert!(matches!(
            result,
            Err(FliqError::Image(ImageError::IoError(e))) if e.kind() == ErrorKind::UnexpectedEof
        ));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
