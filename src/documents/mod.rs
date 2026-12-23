pub(crate) mod edit;
mod external;
mod heif;
mod pdf;
mod sheets;

use crate::{
    convert::image::{self as raster, ImageOptions},
    error::{Code, FliqError, Result},
    formats::{detect, Format},
    output::write_atomic,
};
use image::{DynamicImage, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

fn svg(input: &Path) -> Result<DynamicImage> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let mut opts = usvg::Options {
        fontdb: FONTS
            .get_or_init(|| {
                let mut fonts = usvg::fontdb::Database::new();
                fonts.load_system_fonts();
                Arc::new(fonts)
            })
            .clone(),
        ..Default::default()
    };
    // Embedded data is allowed, arbitrary local files referenced by a drawing are not.
    opts.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_data(&fs::read(input)?, &opts)
        .map_err(|e| FliqError::document(Code::SvgInvalid, e.to_string()))?;
    let w = (tree.size().width() * 2.0).ceil() as u32;
    let h = (tree.size().height() * 2.0).ceil() as u32;
    if u64::from(w) * u64::from(h) > 64_000_000 {
        return Err(FliqError::InvalidDimensions);
    }
    let mut canvas = tiny_skia::Pixmap::new(w, h).ok_or(FliqError::InvalidDimensions)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(2., 2.),
        &mut canvas.as_mut(),
    );
    // tiny-skia stores premultiplied channels. The image encoders expect straight RGBA.
    let mut pixels = canvas.take();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(pixel[3]);
        if a != 0 && a != 255 {
            for c in &mut pixel[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Ok(DynamicImage::ImageRgba8(
        RgbaImage::from_raw(w, h, pixels).ok_or(FliqError::InvalidDimensions)?,
    ))
}

fn picture(path: &Path) -> Result<DynamicImage> {
    match detect(path)? {
        Format::Svg => svg(path),
        Format::Heic => heif::decode(path),
        f if f.is_picture() => raster::decode(path),
        _ => Err(FliqError::UnsupportedFormat),
    }
}

pub(crate) fn combine(mut files: Vec<PathBuf>) -> Result<PathBuf> {
    files.sort_by_cached_key(|p| {
        (
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase(),
            p.clone(),
        )
    });
    let first = files.first().ok_or(FliqError::UnsupportedFormat)?;
    write_atomic(first, Format::Pdf, |file| pdf::write(&files, file))
}

pub(crate) fn convert(
    input: &Path,
    source: Format,
    to: Format,
    opts: &ImageOptions,
    windowed: bool,
) -> Result<PathBuf> {
    use Format::*;
    match (source, to) {
        (Md, Html | Pdf | Docx) | (Docx | Odt | Pptx | Xlsx, Pdf) => {
            external::convert(input, source, to)
        }
        (Csv, Xlsx) | (Xlsx, Csv | Json) => sheets::convert(input, source, to),
        (Pdf, Png | Jpeg) => pdf::pages(input, to, opts, windowed),
        (Svg, Png | Jpeg | Ico) | (Heic, Png | Jpeg) => {
            let pixels = picture(input)?;
            write_atomic(input, to, |f| raster::encode(pixels, to, opts, f))
        }
        (f, Pdf) if f.is_picture() => combine(vec![input.to_owned()]),
        (a, b) if a == b => Ok(input.to_owned()),
        _ => Err(FliqError::UnsupportedFormat),
    }
}
