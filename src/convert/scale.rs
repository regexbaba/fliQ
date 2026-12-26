//! Resampling for every action that changes the size of a picture.
use crate::error::{FliqError, Result};
use fast_image_resize::{
    images::{TypedImage, TypedImageRef},
    pixels::{U8x3, U8x4, U8},
    FilterType, PixelTrait, ResizeAlg, ResizeOptions, Resizer,
};
use image::{imageops, DynamicImage, GrayImage, RgbImage, RgbaImage};

/// Exactly `width` × `height`, whatever the shape of the source.
pub(crate) fn exact(image: &DynamicImage, width: u32, height: u32) -> Result<DynamicImage> {
    if width == 0 || height == 0 || image.width() == 0 || image.height() == 0 {
        return Err(FliqError::InvalidDimensions);
    }
    Ok(with_simd(image, width, height)
        .unwrap_or_else(|| image.resize_exact(width, height, imageops::FilterType::Lanczos3)))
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
fn with_simd(image: &DynamicImage, width: u32, height: u32) -> Option<DynamicImage> {
    let from = (image.width(), image.height());
    let to = (width, height);
    let mut scaled = match image {
        DynamicImage::ImageLuma8(buf) => {
            GrayImage::from_raw(width, height, convolve::<U8>(buf, from, to)?)?.into()
        }
        DynamicImage::ImageRgb8(buf) => {
            RgbImage::from_raw(width, height, convolve::<U8x3>(buf, from, to)?)?.into()
        }
        DynamicImage::ImageRgba8(buf) => {
            RgbaImage::from_raw(width, height, convolve::<U8x4>(buf, from, to)?)?.into()
        }
        _ => return None,
    };
    DynamicImage::set_color_space(&mut scaled, image.color_space()).ok()?;
    Some(scaled)
}

fn convolve<P: PixelTrait>(pixels: &[u8], from: (u32, u32), to: (u32, u32)) -> Option<Vec<u8>> {
    let mut output = vec![0; to.0 as usize * to.1 as usize * size_of::<P>()];
    let source = TypedImageRef::<P>::from_buffer(from.0, from.1, pixels).ok()?;
    let mut target = TypedImage::<P>::from_buffer(to.0, to.1, &mut output).ok()?;
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    Resizer::new()
        .resize_typed(&source, &mut target, &options)
        .ok()?;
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
