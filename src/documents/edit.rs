use super::pdf::{pdf_error, staged_pages, with_pdfium};
use crate::{
    error::{Code, FliqError, Result},
    formats::{detect, Format},
    output::write_variant_with,
    resources::check_cancelled,
};
use pdfium_render::prelude::PdfDocument;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

fn error(code: Code, msg: impl std::fmt::Display) -> FliqError {
    FliqError::document(code, format!("PDF: {msg}"))
}

fn check(path: &Path) -> Result<()> {
    if detect(path)? != Format::Pdf {
        return Err(FliqError::UnsupportedFormat);
    }
    Ok(())
}

pub(crate) fn ranges(spec: &str, count: i32) -> Result<Vec<std::ops::RangeInclusive<i32>>> {
    if spec.len() > 1024 {
        return Err(error(Code::PageSelection, "Page selection too long"));
    }
    let mut total = 0_i64;
    let mut result = Vec::new();
    for part in spec.split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let page = |v: &str| {
            if !v.trim().bytes().all(|b| b.is_ascii_digit()) {
                return Err(error(Code::PageSelection, "Expected a page number"));
            }
            v.trim()
                .parse::<i32>()
                .ok()
                .filter(|i| (1..=count).contains(i))
                .ok_or_else(|| {
                    error(
                        Code::PageSelection,
                        format!("Expected page number in 1..={count}"),
                    )
                })
        };
        let (a, b) = (page(first)?, page(last)?);
        if a > b {
            return Err(error(Code::PageSelection, "Reversed page range"));
        }
        total += i64::from(b - a + 1);
        if total > 65535 {
            return Err(error(Code::PageSelection, "Too many selected pages"));
        }
        result.push(a - 1..=b - 1);
    }
    Ok(result)
}

fn append(
    dest: &mut PdfDocument,
    src: &PdfDocument,
    range: std::ops::RangeInclusive<i32>,
) -> Result<()> {
    let at = dest.pages().len();
    let end = i64::from(at) + i64::from(*range.end()) - i64::from(*range.start()) + 1;
    if range.is_empty() || end > 65535 {
        return Err(error(Code::PdfPages, "Empty PDF or too many pages"));
    }
    check_cancelled()?;
    // One call per range. Fonts and pictures that pages share are copied once
    // per call, so copying page by page would repeat them for every page.
    dest.pages_mut()
        .copy_page_range_from_document(src, range, at)
        .map_err(pdf_error)?;
    if i64::from(dest.pages().len()) != end {
        return Err(error(Code::PdfFailed, "Incomplete page import"));
    }
    Ok(())
}

pub(crate) fn merge(files: &[PathBuf], windowed: bool) -> Result<PathBuf> {
    if files.len() < 2 {
        return Err(error(Code::MergeCount, "Select at least two PDF files"));
    }
    for path in files {
        check_cancelled()?;
        check(path).map_err(|e| e.in_group(path))?;
    }
    with_pdfium(windowed, |engine| {
        let mut dest = engine.create_new_pdf().map_err(pdf_error)?;
        for path in files {
            check_cancelled()?;
            engine
                .load_pdf_from_file(path, None)
                .map_err(pdf_error)
                .and_then(|src| append(&mut dest, &src, 0..=src.pages().len() - 1))
                .map_err(|e| match e {
                    FliqError::Cancelled => e,
                    _ => e.in_group(path),
                })?;
        }
        write_variant_with(&files[0], Format::Pdf, "-merged", |file| save(&dest, file))
    })
}

// PDFium writes in small pieces and needs a writer that owns its file.
fn save(pdf: &PdfDocument, file: &File) -> Result<()> {
    check_cancelled()?;
    let mut writer = BufWriter::new(file.try_clone()?);
    pdf.save_to_writer(&mut writer).map_err(pdf_error)?;
    writer.flush()?;
    check_cancelled()
}

pub(crate) fn extract(input: &Path, pages: &str, windowed: bool) -> Result<PathBuf> {
    check(input)?;
    with_pdfium(windowed, |engine| {
        let src = engine.load_pdf_from_file(input, None).map_err(pdf_error)?;
        let selection = ranges(pages, src.pages().len())?;
        let mut dest = engine.create_new_pdf().map_err(pdf_error)?;
        for range in selection {
            append(&mut dest, &src, range)?;
        }
        write_variant_with(input, Format::Pdf, "-extracted", |file| save(&dest, file))
    })
}

pub(crate) fn split(input: &Path, windowed: bool) -> Result<PathBuf> {
    check(input)?;
    with_pdfium(windowed, |engine| {
        let src = engine.load_pdf_from_file(input, None).map_err(pdf_error)?;
        let count = src.pages().len();
        if !(1..=65535).contains(&count) {
            return Err(error(Code::PdfPages, "Empty PDF or too many pages"));
        }
        let width = count.to_string().len().max(3);
        staged_pages(input, "-split", |dir| {
            for i in 0..count {
                let mut dest = engine.create_new_pdf().map_err(pdf_error)?;
                append(&mut dest, &src, i..=i)?;
                let file = File::create_new(dir.join(format!("page-{:0width$}.pdf", i + 1)))?;
                save(&dest, &file)?;
            }
            Ok(())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges_are_one_based_ordered_and_bounded() {
        assert_eq!(ranges("3, 1-2", 3).unwrap(), [2..=2, 0..=1]);
        for bad in ["", "0", "4", "2-1", "1,", "-1", "3-", "1-3-2"] {
            assert!(ranges(bad, 3).is_err());
        }
    }

    #[test]
    #[ignore = "requires the installed PDFium runtime"]
    fn merge_split_and_extract_preserve_vector_pages() {
        use pdfium_render::prelude::{PdfPagePaperSize, PdfPoints};
        let make = |path: &Path, widths: &[f32]| {
            with_pdfium(false, |pdfium| {
                let mut doc = pdfium.create_new_pdf().map_err(pdf_error)?;
                for &w in widths {
                    doc.pages_mut()
                        .create_page_at_end(PdfPagePaperSize::Custom(
                            PdfPoints::new(w),
                            PdfPoints::new(400.0),
                        ))
                        .map_err(pdf_error)?;
                }
                doc.save_to_file(path).map_err(pdf_error)
            })
            .unwrap();
        };
        let widths = |path: &Path| -> Vec<f32> {
            with_pdfium(false, |pdfium| {
                let doc = pdfium.load_pdf_from_file(path, None).map_err(pdf_error)?;
                let pages = doc.pages();
                (0..pages.len())
                    .map(|i| Ok(pages.get(i).map_err(pdf_error)?.width().value))
                    .collect()
            })
            .unwrap()
        };
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.pdf"), dir.path().join("b.pdf"));
        make(&a, &[100., 200.]);
        make(&b, &[300.]);
        let m1 = merge(&[a.clone(), b.clone()], false).unwrap();
        let m2 = merge(&[a, b], false).unwrap();
        assert_ne!(m1, m2);
        assert_eq!(widths(&m1), vec![100., 200., 300.]);
        let ext = extract(&m1, "3,1-2", false).unwrap();
        assert_eq!(widths(&ext), vec![300., 100., 200.]);
        assert!(extract(&m1, "1-4", false).is_err());
        let s1 = split(&m1, false).unwrap();
        let s2 = split(&m1, false).unwrap();
        assert_ne!(s1, s2);
        for (i, width) in [100., 200., 300.].iter().enumerate() {
            assert_eq!(
                widths(&s1.join(format!("page-{:03}.pdf", i + 1))),
                vec![*width]
            );
        }
    }
}
