use crate::{
    error::{FliqError, Result},
    formats::{detect, Format},
    output::write_atomic,
};
use image::{
    codecs::jpeg::JpegEncoder,
    imageops::{self, FilterType},
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage,
};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug)]
pub struct ImageOptions {
    pub jpeg_quality: u8,
    pub webp_quality: u8,
    pub webp_lossless: bool,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self {
            jpeg_quality: 90,
            webp_quality: 85,
            webp_lossless: false,
        }
    }
}

/// Return the original path for a same-format request.
pub fn convert(input: &Path, to: Format, opts: &ImageOptions) -> Result<PathBuf> {
    let source = detect(input)?;
    if source == to {
        return Ok(input.to_owned());
    }
    if source == Format::Gif {
        // TODO: Preserve animation when multi-frame output is supported.
        eprintln!(
            "warning: {}: only the first GIF frame will be converted",
            input.display()
        );
    }
    let mut decoder = ImageReader::open(input)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    write_atomic(input, to, |file| encode(image, to, opts, file))
}

fn encode(image: DynamicImage, to: Format, opts: &ImageOptions, file: &mut File) -> Result<()> {
    let mut writer = BufWriter::new(file);
    match to {
        Format::Jpeg => {
            let mut pixels = image.into_rgba8();
            for pixel in pixels.pixels_mut() {
                let alpha = u16::from(pixel[3]);
                for channel in &mut pixel.0[..3] {
                    *channel =
                        ((u16::from(*channel) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
                }
            }
            let rgb = DynamicImage::ImageRgba8(pixels).into_rgb8();
            JpegEncoder::new_with_quality(&mut writer, opts.jpeg_quality).encode_image(&rgb)?;
        }
        Format::Webp => {
            let rgba = image.into_rgba8();
            let bytes = webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height())
                .encode_simple(opts.webp_lossless, f32::from(opts.webp_quality))
                .map_err(FliqError::Webp)?;
            writer.write_all(&bytes)?;
        }
        Format::Ico => {
            let scaled = image.resize(256, 256, FilterType::Lanczos3).into_rgba8();
            let mut square = RgbaImage::new(256, 256);
            let left = (256 - scaled.width()) / 2;
            let top = (256 - scaled.height()) / 2;
            imageops::replace(&mut square, &scaled, left.into(), top.into());
            square.write_to(&mut writer, ImageFormat::Ico)?;
        }
        Format::Png => image.write_to(&mut writer, ImageFormat::Png)?,
        Format::Gif => image.into_rgba8().write_to(&mut writer, ImageFormat::Gif)?,
        Format::Bmp => image.into_rgba8().write_to(&mut writer, ImageFormat::Bmp)?,
        Format::Tiff => image
            .into_rgba8()
            .write_to(&mut writer, ImageFormat::Tiff)?,
    }
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
