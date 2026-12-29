//! Resampling for every action that changes the size of a picture.
use crate::error::{FliqError, Result};
use fast_image_resize::{
    images::{TypedCroppedImage, TypedImage, TypedImageRef},
    pixels::{U8x3, U8x4, U8},
    FilterType, PixelTrait, ResizeAlg, ResizeOptions, Resizer,
};
use image::{imageops, DynamicImage, GrayImage, RgbImage, RgbaImage};

/// Exactly `width` × `height`, whatever the shape of the source.
pub(crate) fn exact(image: &DynamicImage, width: u32, height: u32) -> Result<DynamicImage> {
    let all = (0, 0, image.width(), image.height());
    part(image, all, width, height)
}

/// The same for the part of the picture at `x`, `y` with the size `w` × `h`,
/// without a copy of it.
pub(crate) fn part(
    image: &DynamicImage,
    (x, y, w, h): (u32, u32, u32, u32),
    width: u32,
    height: u32,
) -> Result<DynamicImage> {
    let inside =
        |at: u32, size: u32, all: u32| size > 0 && at.checked_add(size).is_some_and(|v| v <= all);
    if width == 0 || height == 0 || !inside(x, w, image.width()) || !inside(y, h, image.height()) {
        return Err(FliqError::InvalidDimensions);
    }
    if let Some(scaled) = with_simd(image, (x, y, w, h), (width, height)) {
        return Ok(scaled);
    }
    let filter = imageops::FilterType::Lanczos3;
    Ok(if (w, h) == (image.width(), image.height()) {
        image.resize_exact(width, height, filter)
    } else {
        let copy = image.crop_imm(x, y, w, h);
        copy.resize_exact(width, height, filter)
    })
}

/// As large as possible with neither side above `edge`.
pub(crate) fn within(image: &DynamicImage, edge: u32) -> Result<DynamicImage> {
    let (w, h) = (image.width(), image.height());
    let ratio = f64::from(edge) / f64::from(w.max(h).max(1));
    let side = |v: u32| ((f64::from(v) * ratio).round() as u32).max(1);
    exact(image, side(w), side(h))
}

/// Uses the vector instructions of the processor and several threads. Color is
/// weighted by alpha, so transparent edges get no dark fringe. Only the pixel
/// types of ordinary pictures are compiled in: each one adds to the size of the
/// program, and with it to the time it takes to start.
fn with_simd(
    image: &DynamicImage,
    part: (u32, u32, u32, u32),
    to: (u32, u32),
) -> Option<DynamicImage> {
    let size = (image.width(), image.height());
    let (width, height) = to;
    let mut scaled = match image {
        DynamicImage::ImageLuma8(buf) => {
            GrayImage::from_raw(width, height, convolve::<U8>(buf, size, part, to)?)?.into()
        }
        DynamicImage::ImageRgb8(buf) => {
            RgbImage::from_raw(width, height, convolve::<U8x3>(buf, size, part, to)?)?.into()
        }
        DynamicImage::ImageRgba8(buf) => {
            RgbaImage::from_raw(width, height, convolve::<U8x4>(buf, size, part, to)?)?.into()
        }
        _ => return None,
    };
    DynamicImage::set_color_space(&mut scaled, image.color_space()).ok()?;
    Some(scaled)
}

/// Works through the picture from top to bottom in bands. The resizer keeps every
/// row that it reads in the new width, and with transparency also in the old
/// one, which for the whole picture can take as much memory as the picture.
/// A larger result needs more than that itself, so it is made in one go.
fn convolve<P: PixelTrait>(
    pixels: &[u8],
    size: (u32, u32),
    (x, y, w, h): (u32, u32, u32, u32),
    to: (u32, u32),
) -> Option<Vec<u8>> {
    /// About how many rows of the source make up a band.
    const ROWS: f64 = 512.;
    let mut output = vec![0; to.0 as usize * to.1 as usize * size_of::<P>()];
    let source = TypedImageRef::<P>::from_buffer(size.0, size.1, pixels).ok()?;
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    let mut resizer = Resizer::new();
    let (height, scale) = (f64::from(h), f64::from(h) / f64::from(to.1));
    // The filter reads three pixels of the smaller picture to both sides.
    let reach = ((3. * scale.max(1.)).ceil() as u32).saturating_add(1);
    let band = if scale > 1. {
        (ROWS / scale).ceil().max(16.) as usize
    } else {
        to.1 as usize
    };
    let row = to.0 as usize * size_of::<P>();
    for (index, target) in output.chunks_mut(row * band).enumerate() {
        let (first, rows) = (index * band, target.len() / row);
        let top = first as f64 * scale;
        let bottom = ((first + rows) as f64 * scale).min(height);
        let start = (top as u32).saturating_sub(reach);
        let end = (bottom.ceil() as u32).saturating_add(reach).min(h);
        let view = TypedCroppedImage::from_ref(&source, x, y + start, w, end - start).ok()?;
        let mut target = TypedImage::<P>::from_buffer(to.0, rows as u32, target).ok()?;
        let options = options.crop(0., top - f64::from(start), f64::from(w), bottom - top);
        resizer.resize_typed(&view, &mut target, &options).ok()?;
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GenericImageView;

    fn photo(w: u32, h: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| {
            let wave = |f: f32| ((f.sin() + 1.0) * 127.0) as u8;
            image::Rgb([
                wave(x as f32 / 9.0),
                wave(y as f32 / 7.0),
                wave((x + y) as f32 / 23.0),
            ])
        }))
    }

    #[test]
    fn same_picture_as_the_plain_filter_in_every_pixel_type() {
        let source = photo(301, 200);
        for image in [
            source.clone(),
            source.to_rgba8().into(),
            source.to_luma8().into(),
            source.to_luma_alpha8().into(),
            source.to_rgb16().into(),
            source.to_rgba16().into(),
            source.to_luma16().into(),
            source.to_luma_alpha16().into(),
            source.to_rgb32f().into(),
        ] {
            for (w, h) in [(120, 80), (77, 200), (450, 310)] {
                let fast = exact(&image, w, h).unwrap();
                assert_eq!(fast.color(), image.color());
                assert_eq!(fast.dimensions(), (w, h));
                let plain = image.resize_exact(w, h, imageops::FilterType::Lanczos3);
                for (a, b) in fast.to_rgb8().iter().zip(plain.to_rgb8().iter()) {
                    assert!(a.abs_diff(*b) <= 3, "{:?} {w}x{h}: {a} {b}", image.color());
                }
            }
        }
    }

    #[test]
    fn bands_leave_no_seams_and_a_part_equals_its_copy() {
        let source = photo(700, 1900);
        for image in [source.clone(), source.to_rgba8().into()] {
            for (w, h) in [(350, 950), (333, 1111), (900, 2443), (700, 611), (90, 7)] {
                let mut whole = vec![0; (w * h) as usize * 3];
                let rgb = image.to_rgb8();
                let from = TypedImageRef::<U8x3>::from_buffer(700, 1900, &rgb).unwrap();
                let mut to = TypedImage::<U8x3>::from_buffer(w, h, &mut whole).unwrap();
                Resizer::new().resize_typed(&from, &mut to, None).unwrap();
                let bands = exact(&image, w, h).unwrap().into_rgb8().into_raw();
                let pairs = || bands.iter().zip(&whole);
                assert!(pairs().all(|(a, b)| a.abs_diff(*b) <= 1), "{w}x{h}");
                let other = pairs().filter(|(a, b)| a != b).count();
                assert!(other * 1000 <= whole.len(), "{w}x{h} {other}");
                let copy = exact(&image.crop_imm(31, 47, 600, 1500), w, h).unwrap();
                assert!(part(&image, (31, 47, 600, 1500), w, h).unwrap() == copy);
            }
        }
        assert!(part(&source, (200, 0, 501, 10), 5, 5).is_err());
        assert!(part(&source, (0, u32::MAX, 5, 10), 5, 5).is_err());
    }

    #[test]
    fn transparent_pixels_do_not_darken_the_edge() {
        let image = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(64, 64, |x, _| {
            image::Rgba(if x < 32 {
                [255, 200, 100, 255]
            } else {
                [0, 0, 0, 0]
            })
        }));
        let scaled = exact(&image, 15, 15).unwrap().into_rgba8();
        // The filter itself sharpens an edge a little, so some difference is normal.
        for pixel in scaled.pixels().filter(|p| p[3] > 32) {
            assert!(pixel[0] >= 245 && pixel[1].abs_diff(200) <= 16, "{pixel:?}");
        }
    }

    #[test]
    fn keeps_the_shape_inside_a_square() {
        assert_eq!(
            within(&photo(300, 200), 150).unwrap().dimensions(),
            (150, 100)
        );
        assert_eq!(within(&photo(3, 900), 90).unwrap().dimensions(), (1, 90));
        assert!(exact(&photo(3, 3), 0, 4).is_err());
    }
}
