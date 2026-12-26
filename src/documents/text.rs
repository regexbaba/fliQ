//! Reads the text of pictures and scanned pages with the recognizer of Windows.
//! Nothing leaves the computer.
use crate::error::{Code, FliqError, Result};
use std::path::{Path, PathBuf};

#[cfg(not(windows))]
pub(crate) fn extract(_input: &Path, _windowed: bool) -> Result<PathBuf> {
    Err(FliqError::document(
        Code::WindowsOnly,
        "text recognition requires Windows",
    ))
}

#[cfg(windows)]
pub(crate) use recognizer::extract;

#[cfg(windows)]
mod recognizer {
    use super::*;
    use crate::{
        documents::{pdf, picture},
        formats::{detect, Format},
        output::write_variant,
        resources::check_cancelled,
    };
    use image::{imageops::FilterType, DynamicImage, GrayImage};
    use pdfium_render::prelude::{PdfPage, PdfRenderConfig};
    use windows::{
        Globalization::Language,
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::{OcrEngine, OcrResult},
        Security::Cryptography::CryptographicBuffer,
    };

    /// Letters of a usual page are about 30 pixels high at this size.
    const PAGE: f32 = 2600.0;
    /// Smaller pictures are enlarged, because tiny letters are not recognized.
    const SMALL: u32 = 1300;

    fn failure(error: windows::core::Error) -> FliqError {
        FliqError::document(Code::Internal, format!("Windows text recognition: {error}"))
    }

    struct Reader {
        engine: OcrEngine,
        /// Chinese and Japanese are written without spaces between words.
        spaced: bool,
        largest: u32,
    }

    impl Reader {
        /// The languages of the user come first, then any that is installed.
        fn new() -> Result<Self> {
            let engine = OcrEngine::TryCreateFromUserProfileLanguages()
                .or_else(|_| {
                    let language: Language = OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?;
                    OcrEngine::TryCreateFromLanguage(&language)
                })
                .map_err(|e| {
                    let text = format!("no recognition language is installed: {e}");
                    FliqError::document(Code::OcrMissing, text)
                })?;
            let tag = engine
                .RecognizerLanguage()
                .and_then(|language| language.LanguageTag())
                .map_err(failure)?
                .to_string_lossy();
            Ok(Self {
                engine,
                spaced: !["zh", "ja"].iter().any(|start| tag.starts_with(start)),
                largest: OcrEngine::MaxImageDimension().map_err(failure)?,
            })
        }

        fn read(&self, image: DynamicImage) -> Result<String> {
            let gray = prepare(image, self.largest);
            let (width, height) = gray.dimensions();
            let result = CryptographicBuffer::CreateFromByteArray(gray.as_raw())
                .and_then(|buffer| {
                    SoftwareBitmap::CreateCopyFromBuffer(
                        &buffer,
                        BitmapPixelFormat::Gray8,
                        width as i32,
                        height as i32,
                    )
                })
                .and_then(|bitmap| self.engine.RecognizeAsync(&bitmap)?.join())
                .map_err(failure)?;
            self.lines(&result).map_err(failure)
        }

        /// Lines as they are printed, with an empty one where the picture has a gap.
        fn lines(&self, result: &OcrResult) -> windows::core::Result<String> {
            let mut text = String::new();
            let mut last: Option<(f32, f32)> = None;
            for line in result.Lines()? {
                let (mut top, mut bottom) = (f32::MAX, 0f32);
                for word in line.Words()? {
                    let area = word.BoundingRect()?;
                    top = top.min(area.Y);
                    bottom = bottom.max(area.Y + area.Height);
                }
                if let Some((above, below)) = last {
                    text.push('\n');
                    let height = (bottom - top).max(below - above);
                    if top - below > height || bottom < above {
                        text.push('\n');
                    }
                }
                last = Some((top, bottom));
                let words = line.Text()?.to_string_lossy();
                if self.spaced {
                    text.push_str(words.trim_end());
                } else {
                    text.extend(words.chars().filter(|c| *c != ' '));
                }
            }
            Ok(text)
        }
    }

    /// Dark letters on white in a size that the recognizer accepts.
    fn prepare(image: DynamicImage, largest: u32) -> GrayImage {
        let image = if image.color().has_alpha() {
            let mut rgba = image.into_rgba8();
            for pixel in rgba.pixels_mut() {
                let alpha = u32::from(pixel[3]);
                for channel in &mut pixel.0[..3] {
                    *channel = ((u32::from(*channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
                }
                pixel[3] = 255;
            }
            DynamicImage::ImageRgba8(rgba)
        } else {
            image
        };
        let gray = image.into_luma8();
        let (width, height) = gray.dimensions();
        let longest = width.max(height).max(1);
        let scaled = |to: u32, filter| {
            let side = |n: u32| {
                ((u64::from(n) * u64::from(to)).div_ceil(u64::from(longest)) as u32).clamp(1, to)
            };
            image::imageops::resize(&gray, side(width), side(height), filter)
        };
        if longest > largest {
            scaled(largest, FilterType::Triangle)
        } else if longest < SMALL {
            scaled((longest * 2).min(largest), FilterType::CatmullRom)
        } else {
            gray
        }
    }

    fn rendered(page: &PdfPage) -> Result<DynamicImage> {
        let longest = page.width().value.max(page.height().value).max(1.0);
        // An extremely long page would become unreadable, and is rare.
        let config = PdfRenderConfig::new().scale_page_by_factor((PAGE / longest).min(6.0));
        page.render_with_config(&config)
            .and_then(|bitmap| bitmap.as_image())
            .map_err(pdf::pdf_error)
    }

    fn document(input: &Path, windowed: bool) -> Result<Vec<String>> {
        pdf::with_pdfium(windowed, |pdfium| {
            let file = pdfium
                .load_pdf_from_file(input, None)
                .map_err(pdf::pdf_error)?;
            let mut reader = None;
            let mut pages = Vec::new();
            for page in file.pages().iter() {
                check_cancelled()?;
                let stored = page.text().map(|text| text.all()).unwrap_or_default();
                // A scan often carries only a page number or a stamp as text.
                if stored.chars().filter(|c| c.is_alphanumeric()).count() >= 16 {
                    pages.push(stored.replace("\r\n", "\n"));
                    continue;
                }
                if reader.is_none() {
                    reader = Some(Reader::new()?);
                }
                let read = match &reader {
                    Some(reader) => reader.read(rendered(&page)?)?,
                    None => String::new(),
                };
                pages.push(if read.trim().is_empty() { stored } else { read });
            }
            Ok(pages)
        })
    }

    pub(crate) fn extract(input: &Path, windowed: bool) -> Result<PathBuf> {
        let pages = match detect(input)? {
            Format::Pdf => document(input, windowed)?,
            format if format.is_picture() => vec![Reader::new()?.read(picture(input)?.0)?],
            _ => return Err(FliqError::UnsupportedFormat),
        };
        let pages: Vec<_> = pages
            .iter()
            .map(|page| page.trim())
            .filter(|page| !page.is_empty())
            .collect();
        if pages.is_empty() {
            return Err(FliqError::document(Code::NoText, "no text was found"));
        }
        // Older editors show a file without carriage returns as a single line.
        let text = pages.join("\n\n").replace('\n', "\r\n") + "\r\n";
        write_variant(input, Format::Txt, "", text.as_bytes())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn pictures_get_a_readable_size() {
            let size = |w, h| prepare(DynamicImage::new_rgb8(w, h), 5000).dimensions();
            assert_eq!(size(400, 100), (800, 200));
            assert_eq!(size(2000, 1000), (2000, 1000));
            assert_eq!(size(10_000, 1), (5000, 1));
            // Transparent areas count as white paper.
            let clear = DynamicImage::ImageRgba8(image::RgbaImage::new(2000, 2));
            assert!(prepare(clear, 5000).pixels().all(|p| p[0] == 255));
        }

        #[test]
        #[ignore = "requires a recognition language in Windows"]
        fn printed_text_is_read_and_a_blank_picture_is_reported() {
            let dir = tempfile::tempdir().unwrap();
            let svg = dir.path().join("note.svg");
            std::fs::write(
                &svg,
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="700" height="260"><rect width="700" height="260" fill="#fff"/><g font-family="Arial" font-size="34"><text x="30" y="60">Invoice number 48213</text><text x="30" y="110">Total amount 1250</text><text x="30" y="230">Best regards</text></g></svg>"##,
            )
            .unwrap();
            let output = extract(&svg, false).unwrap();
            assert_eq!(output.extension().unwrap(), "txt");
            assert_eq!(
                std::fs::read_to_string(&output).unwrap(),
                "Invoice number 48213\r\nTotal amount 1250\r\n\r\nBest regards\r\n"
            );
            let blank = dir.path().join("blank.png");
            DynamicImage::ImageLuma8(GrayImage::from_pixel(500, 500, image::Luma([255])))
                .save(&blank)
                .unwrap();
            assert_eq!(extract(&blank, false).unwrap_err().code(), Code::NoText);
        }
    }
}
