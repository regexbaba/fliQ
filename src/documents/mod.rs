pub(crate) mod edit;
pub(crate) mod external;
pub(crate) mod heif;
pub(crate) mod password;
mod pdf;
pub(crate) mod shrink;
pub(crate) mod text;
#[cfg(windows)]
pub(crate) use pdf::first_page;
pub(crate) use pdf::staged_pages;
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
    sync::{Arc, Mutex, OnceLock},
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
    // Embedded data is allowed, arbitrary local files referenced by a drawing
    // are not. Report them, since the result would lack those pictures.
    let linked = Arc::new(Mutex::new(None::<String>));
    let found = linked.clone();
    opts.image_href_resolver.resolve_string = Box::new(move |href, _| {
        if let Ok(mut first) = found.lock() {
            first.get_or_insert_with(|| href.chars().take(200).collect());
        }
        None
    });
    let tree = usvg::Tree::from_data(&fs::read(input)?, &opts)
        .map_err(|e| FliqError::document(Code::SvgInvalid, e.to_string()))?;
    if let Some(href) = linked.lock().ok().and_then(|mut first| first.take()) {
        let text = format!("the drawing links to a picture outside the file: {href}");
        return Err(FliqError::document(Code::SvgLinked, text));
    }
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

fn picture(path: &Path) -> Result<raster::Decoded> {
    match detect(path)? {
        Format::Svg => Ok((svg(path)?, None)),
        Format::Heic => heif::decode(path),
        Format::Avif => crate::convert::avif::decode(path),
        f if f.is_picture() => raster::decode(path),
        _ => Err(FliqError::UnsupportedFormat),
    }
}

/// Sort by file name the way file managers list it, so page 2 precedes page 10.
pub(crate) fn sort_by_name(files: &mut [PathBuf]) {
    files.sort_by_cached_key(|path| name_key(path));
}

/// What [`sort_by_name`] compares.
pub(crate) fn name_key(path: &Path) -> impl Ord {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    (natural_key(&name.to_lowercase()), path.to_owned())
}

/// Digit runs compare by value. The digits stay as text, so any length works.
fn natural_key(name: &str) -> Vec<(bool, usize, String)> {
    name.as_bytes()
        .chunk_by(|a, b| a.is_ascii_digit() == b.is_ascii_digit())
        .map(|run| {
            let text = String::from_utf8_lossy(run);
            if run[0].is_ascii_digit() {
                let digits = text.trim_start_matches('0');
                (false, digits.len(), digits.to_owned())
            } else {
                (true, 0, text.into_owned())
            }
        })
        .collect()
}

pub(crate) fn combine(mut files: Vec<PathBuf>) -> Result<PathBuf> {
    sort_by_name(&mut files);
    combine_in_order(files)
}

/// The first file gives the PDF its name.
pub(crate) fn combine_in_order(files: Vec<PathBuf>) -> Result<PathBuf> {
    let first = files.first().ok_or(FliqError::UnsupportedFormat)?;
    let suffix = if files.len() > 1 { "-combined" } else { "" };
    crate::output::write_variant_with(first, Format::Pdf, suffix, |file| pdf::write(&files, file))
}

/// How many pages a file adds to a joined PDF.
#[cfg(windows)]
pub(crate) fn page_count(path: &Path) -> Result<usize> {
    match detect(path)? {
        // Reads the page tree alone, without the PDF engine.
        Format::Pdf => lopdf::Document::load_metadata(path)
            .map(|found| found.page_count as usize)
            .map_err(|e| FliqError::document(Code::PdfFailed, e.to_string())),
        Format::Tiff => Ok(crate::convert::tiff::pages(path)?.len()),
        f if f.is_picture() => Ok(1),
        _ => Err(FliqError::UnsupportedFormat),
    }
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
        (Md, Html | Pdf | Docx) | (Docx, Md) | (Docx | Odt | Pptx | Xlsx, Pdf) => {
            external::convert(input, source, to)
        }
        (Csv, Xlsx) | (Xlsx, Csv | Json) => sheets::convert(input, source, to),
        (Pdf, Png | Jpeg) => pdf::pages(input, to, opts, windowed),
        (Svg, Png | Jpeg | Ico) | (Heic | Avif, Png | Jpeg | Webp) => {
            let (pixels, profile) = picture(input)?;
            write_atomic(input, to, |f| {
                raster::encode(pixels, profile.as_deref(), to, opts, f)
            })
        }
        (f, Pdf) if f.is_picture() => combine(vec![input.to_owned()]),
        (a, b) if a == b => Ok(input.to_owned()),
        _ => Err(FliqError::UnsupportedFormat),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_with_a_linked_picture_is_refused_but_embedded_ones_work() {
        let dir = tempfile::tempdir().unwrap();
        let png = include_bytes!("../../tests/fixtures/sample.png");
        fs::write(dir.path().join("photo.png"), png).unwrap();
        let input = dir.path().join("poster.svg");
        let draw = |href: &str| {
            let text = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><image href="{href}" width="40" height="40"/></svg>"#
            );
            fs::write(&input, text).unwrap();
            svg(&input)
        };
        for href in ["photo.png", "https://example.com/photo.png"] {
            let error = draw(href).unwrap_err();
            assert_eq!(error.code(), Code::SvgLinked);
            assert!(error.to_string().contains(href));
        }
        let data = png.iter().map(|b| format!("%{b:02X}")).collect::<String>();
        let image = draw(&format!("data:image/png,{data}")).unwrap();
        assert!(image.into_rgba8().pixels().any(|p| p[3] != 0));
    }

    #[test]
    fn names_sort_by_number_like_the_file_manager() {
        let sorted = [
            "10.png",
            "photo.png",
            "Sayfa 1.png",
            "sayfa 02.png",
            "Sayfa 2b.png",
            "sayfa 10.png",
            "sayfa 99999999999999999999999.png",
            "çizim 3.png",
            "çizim 20.png",
        ];
        let mut files: Vec<PathBuf> = sorted.iter().rev().map(PathBuf::from).collect();
        sort_by_name(&mut files);
        assert_eq!(files, sorted.map(PathBuf::from));
        // The folder decides only between equal names.
        let mut files = ["b/1.png", "a/2.png", "a/1.png"].map(PathBuf::from);
        sort_by_name(&mut files);
        assert_eq!(files, ["a/1.png", "b/1.png", "a/2.png"].map(PathBuf::from));
    }
}
