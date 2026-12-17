use super::image::{decode, ImageOptions};
use crate::{
    error::{FliqError, Result},
    formats::{detect, Format},
    output::write_variant,
};
use img_parts::webp::{WebP, CHUNK_ANIM, CHUNK_ANMF, CHUNK_VP8L};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn enough_savings(input: u64, output: usize) -> bool {
    input > 0 && (output as u128) * 100 <= u128::from(input) * 97
}

pub(super) fn compress(input: &Path, opts: &ImageOptions) -> Result<PathBuf> {
    let format = detect(input)?;
    let size = fs::metadata(input)?.len();
    let bytes = match format {
        Format::Jpeg => {
            let rgb = decode(input)?.into_rgb8();
            if rgb.width() > 65500 || rgb.height() > 65500 || rgb.is_empty() {
                return Err(FliqError::InvalidDimensions);
            }
            let mut encoder = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
            encoder.set_size(rgb.width() as usize, rgb.height() as usize);
            encoder.set_quality(f32::from(opts.jpeg_quality));
            let mut writer = encoder.start_compress(Vec::new())?;
            writer.write_scanlines(&rgb)?;
            writer.finish()?
        }
        Format::Png => {
            let mut options = oxipng::Options::from_preset(2);
            options.strip = oxipng::StripChunks::Safe;
            oxipng::optimize_from_memory(&fs::read(input)?, &options)?
        }
        Format::Webp => {
            let container = WebP::from_bytes(fs::read(input)?.into())?;
            if container.has_chunk(CHUNK_ANIM) || container.has_chunk(CHUNK_ANMF) {
                return Err(FliqError::AnimatedWebp);
            }
            let lossless = container.has_chunk(CHUNK_VP8L);
            let rgba = decode(input)?.into_rgba8();
            webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height())
                .encode_simple(lossless, 80.0)
                .map_err(FliqError::Webp)?
                .to_vec()
        }
        _ => return Err(FliqError::UnsupportedFormat),
    };
    // Decide before publication so an insufficient result is never visible.
    if !enough_savings(size, bytes.len()) {
        return Ok(input.to_owned());
    }
    write_variant(input, format, "-compressed", &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threshold_is_inclusive_without_rounding() {
        assert!(enough_savings(100, 97));
        assert!(!enough_savings(100, 98));
        assert!(!enough_savings(101, 98));
        assert!(!enough_savings(101, 102));
    }
}
