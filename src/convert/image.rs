use crate::{
    error::{FliqError, Result},
    formats::{detect, Format},
    output::write_atomic,
};
use image::{
    codecs::jpeg::JpegEncoder,
    imageops::{self, FilterType},
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgb, RgbImage, Rgba, RgbaImage,
};
use std::{
    fs::File,
    io::{BufRead, BufWriter, Seek, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ImageOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<crate::profiles::Profile>,
    pub resize: super::size::Resize,
    pub video_quality: crate::config::VideoQuality,
    pub video_target_kb: u32,
    pub pdf_pages: String,
    pub target_kb: u32,
    pub jpeg_quality: u8,
    pub webp_quality: u8,
    pub webp_lossless: bool,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self {
            profile: None,
            resize: Default::default(),
            video_quality: Default::default(),
            video_target_kb: 25000,
            pdf_pages: "1".into(),
            target_kb: 1000,
            jpeg_quality: 90,
            webp_quality: 85,
            webp_lossless: false,
        }
    }
}

/// Return the original path for a same-format request.
pub fn convert(input: &Path, to: Format, opts: &ImageOptions) -> Result<PathBuf> {
    convert_detected(input, detect(input)?, to, opts)
}

pub(super) fn convert_detected(
    input: &Path,
    source: Format,
    to: Format,
    opts: &ImageOptions,
) -> Result<PathBuf> {
    if source.is_video() || source.is_audio() || to.is_video() || to.is_audio() {
        return Err(FliqError::UnsupportedFormat);
    }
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
    let image = decode(input)?;
    write_atomic(input, to, |file| encode(image, to, opts, file))
}

pub(crate) fn decode(input: &Path) -> Result<DynamicImage> {
    decode_reader(ImageReader::open(input)?)
}

pub(super) fn decode_reader(reader: ImageReader<impl BufRead + Seek>) -> Result<DynamicImage> {
    let mut decoder = reader.with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

pub(crate) fn on_white(pixel: &Rgba<u8>) -> [u8; 3] {
    let [r, g, b, a] = pixel.0;
    let a = u16::from(a);
    [r, g, b].map(|c| ((u16::from(c) * a + 255 * (255 - a) + 127) / 255) as u8)
}

pub(super) fn encode_webp(
    image: DynamicImage,
    lossless: bool,
    quality: u8,
) -> Result<webp::WebPMemory> {
    let rgba = image.into_rgba8();
    webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height())
        .encode_simple(lossless, f32::from(quality))
        .map_err(FliqError::Webp)
}

pub(crate) fn encode(
    image: DynamicImage,
    to: Format,
    opts: &ImageOptions,
    file: &mut File,
) -> Result<()> {
    let mut writer = BufWriter::new(file);
    match to {
        Format::Jpeg => {
            let rgb = if image.color().has_alpha() {
                let pixels = image.into_rgba8();
                RgbImage::from_fn(pixels.width(), pixels.height(), |x, y| {
                    Rgb(on_white(pixels.get_pixel(x, y)))
                })
            } else {
                image.into_rgb8()
            };
            JpegEncoder::new_with_quality(&mut writer, opts.jpeg_quality).encode_image(&rgb)?;
        }
        Format::Webp => {
            writer.write_all(&encode_webp(image, opts.webp_lossless, opts.webp_quality)?)?;
        }
        Format::Ico => write_icon(image, &mut writer)?,
        Format::Png => image.write_to(&mut writer, ImageFormat::Png)?,
        Format::Gif => image.into_rgba8().write_to(&mut writer, ImageFormat::Gif)?,
        Format::Bmp => image.into_rgba8().write_to(&mut writer, ImageFormat::Bmp)?,
        Format::Tiff => image
            .into_rgba8()
            .write_to(&mut writer, ImageFormat::Tiff)?,
        _ => return Err(FliqError::UnsupportedFormat),
    }
    writer.flush()?;
    Ok(())
}

fn write_icon(image: DynamicImage, writer: impl Write) -> Result<()> {
    use ico::{IconDir, IconDirEntry, IconImage, ResourceType};
    let mut dir = IconDir::new(ResourceType::Icon);
    for size in [16, 32, 48, 256] {
        let mut scaled = image.resize(size, size, FilterType::Lanczos3).into_rgba8();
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
