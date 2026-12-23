use crate::error::Result;
use image::{DynamicImage, ImageEncoder};
use img_parts::{webp::WebP, Bytes, ImageICC};
use moxcms::{ColorProfile, Layout};

pub(crate) const MAX_SIZE: usize = 4 * 1024 * 1024;

pub(crate) fn keep(data: Vec<u8>) -> Option<Vec<u8>> {
    if data.len() > MAX_SIZE
        || data.get(16..20)? != b"RGB "
        || data[..4] != (data.len() as u32).to_be_bytes()
    {
        return None;
    }
    let profile = ColorProfile::new_from_slice(&data).ok()?;
    (!is_srgb(&profile)).then_some(data)
}

// Match matrix and tone curves, since profile names vary by vendor and language.
fn is_srgb(profile: &ColorProfile) -> bool {
    let srgb = ColorProfile::new_srgb();
    if profile.lut_a_to_b_perceptual.is_some()
        || profile.lut_a_to_b_colorimetric.is_some()
        || profile.lut_a_to_b_saturation.is_some()
        || profile
            .colorant_matrix()
            .v
            .iter()
            .flatten()
            .zip(srgb.colorant_matrix().v.iter().flatten())
            .any(|(a, b)| (a - b).abs() > 0.001)
    {
        return false;
    }
    let Some(reference) = srgb.red_trc.and_then(|c| c.make_linear_evaluator().ok()) else {
        return false;
    };
    [&profile.red_trc, &profile.green_trc, &profile.blue_trc]
        .into_iter()
        .all(|curve| {
            curve
                .as_ref()
                .and_then(|c| c.make_linear_evaluator().ok())
                .is_some_and(|curve| {
                    (0..=255).all(|i| {
                        let x = i as f32 / 255.;
                        (curve.evaluate_value(x) - reference.evaluate_value(x)).abs() < 0.0005
                    })
                })
        })
}

pub(crate) fn to_srgb(image: &mut DynamicImage, data: &[u8]) {
    let Ok(src) = ColorProfile::new_from_slice(data) else {
        return;
    };
    let dst = ColorProfile::new_srgb();
    let stride = image.width() as usize * image.color().channel_count() as usize;
    let convert8 = |pixels: &mut [u8], layout| {
        if let Ok(t) = src.create_transform_8bit(layout, &dst, layout, Default::default()) {
            transform_rows(pixels, stride, t.as_ref());
        }
    };
    let convert16 = |pixels: &mut [u16], layout| {
        if let Ok(t) = src.create_transform_16bit(layout, &dst, layout, Default::default()) {
            transform_rows(pixels, stride, t.as_ref());
        }
    };
    let convert_float = |pixels: &mut [f32], layout| {
        if let Ok(t) = src.create_transform_f32(layout, &dst, layout, Default::default()) {
            transform_rows(pixels, stride, t.as_ref());
        }
    };
    match image {
        DynamicImage::ImageRgb8(buf) => convert8(buf, Layout::Rgb),
        DynamicImage::ImageRgba8(buf) => convert8(buf, Layout::Rgba),
        DynamicImage::ImageRgb16(buf) => convert16(buf, Layout::Rgb),
        DynamicImage::ImageRgba16(buf) => convert16(buf, Layout::Rgba),
        DynamicImage::ImageRgb32F(buf) => convert_float(buf, Layout::Rgb),
        DynamicImage::ImageRgba32F(buf) => convert_float(buf, Layout::Rgba),
        _ => {}
    }
}

fn transform_rows<T: Copy + Default>(
    pixels: &mut [T],
    stride: usize,
    transform: &dyn moxcms::TransformExecutor<T>,
) {
    if pixels.is_empty() {
        return;
    }
    let mut output = vec![T::default(); stride];
    for row in pixels.chunks_exact_mut(stride) {
        if transform.transform(row, &mut output).is_err() {
            return;
        }
        row.copy_from_slice(&output);
    }
}

pub(super) fn tagged<E: ImageEncoder>(mut encoder: E, profile: Option<&[u8]>) -> Result<E> {
    if let Some(data) = profile {
        encoder
            .set_icc_profile(data.to_vec())
            .map_err(image::ImageError::Unsupported)?;
    }
    Ok(encoder)
}

pub(super) fn webp(bytes: Vec<u8>, profile: Option<&[u8]>) -> Result<Vec<u8>> {
    let Some(data) = profile else {
        return Ok(bytes);
    };
    let mut webp = WebP::from_bytes(bytes.into())?;
    webp.set_icc_profile(Some(Bytes::copy_from_slice(data)));
    Ok(webp.encoder().bytes().into())
}
