use crate::error::{Code, FliqError, Result};
use std::{
    fs::File,
    io::{Read, Seek},
    path::Path,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Png,
    #[serde(rename = "jpg", alias = "jpeg", alias = "jfif")]
    Jpeg,
    Webp,
    Gif,
    Bmp,
    #[serde(alias = "tif")]
    Tiff,
    Mp4,
    Mov,
    Mkv,
    Avi,
    Webm,
    Wav,
    Flac,
    M4a,
    Ogg,
    Mp3,
    Md,
    Docx,
    Odt,
    Pptx,
    Xlsx,
    Pdf,
    Csv,
    Svg,
    #[serde(alias = "heif")]
    Heic,
    Avif,
    Json,
    Html,
    Ico,
    Txt,
}

impl Format {
    pub(crate) fn is_picture(self) -> bool {
        matches!(
            self,
            Self::Png
                | Self::Jpeg
                | Self::Webp
                | Self::Gif
                | Self::Bmp
                | Self::Tiff
                | Self::Ico
                | Self::Svg
                | Self::Heic
                | Self::Avif
        )
    }
    pub(crate) fn is_video(self) -> bool {
        matches!(
            self,
            Self::Mp4 | Self::Mov | Self::Mkv | Self::Avi | Self::Webm
        )
    }
    pub(crate) fn is_audio(self) -> bool {
        matches!(
            self,
            Self::Wav | Self::Flac | Self::M4a | Self::Ogg | Self::Mp3
        )
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Mp4 => "mp4",
            Self::Mov => "mov",
            Self::Mkv => "mkv",
            Self::Avi => "avi",
            Self::Webm => "webm",
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::M4a => "m4a",
            Self::Ogg => "ogg",
            Self::Mp3 => "mp3",
            Self::Md => "md",
            Self::Docx => "docx",
            Self::Odt => "odt",
            Self::Pptx => "pptx",
            Self::Xlsx => "xlsx",
            Self::Pdf => "pdf",
            Self::Csv => "csv",
            Self::Svg => "svg",
            Self::Heic => "heic",
            Self::Avif => "avif",
            Self::Json => "json",
            Self::Html => "html",
            Self::Ico => "ico",
            Self::Txt => "txt",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Gif => "GIF",
            Self::Bmp => "BMP",
            Self::Tiff => "TIFF",
            Self::Mp4 => "MP4",
            Self::Mov => "MOV",
            Self::Mkv => "MKV",
            Self::Avi => "AVI",
            Self::Webm => "WebM",
            Self::Wav => "WAV",
            Self::Flac => "FLAC",
            Self::M4a => "M4A",
            Self::Ogg => "OGG",
            Self::Mp3 => "MP3",
            Self::Md => "Markdown",
            Self::Docx => "DOCX",
            Self::Odt => "ODT",
            Self::Pptx => "PPTX",
            Self::Xlsx => "XLSX",
            Self::Pdf => "PDF",
            Self::Csv => "CSV",
            Self::Svg => "SVG",
            Self::Heic => "HEIC",
            Self::Avif => "AVIF",
            Self::Json => "JSON",
            Self::Html => "HTML",
            Self::Ico => "ICO",
            Self::Txt => "TXT",
        }
    }

    /// The format that the file name promises, without reading the file.
    #[cfg(windows)]
    pub(crate) fn from_name(path: &std::path::Path) -> Option<Self> {
        Self::from_extension_str(&path.extension()?.to_string_lossy())
    }

    pub fn from_extension_str(extension: &str) -> Option<Self> {
        use serde::{de::value, Deserialize};

        // Use the same canonical names and aliases as config and IPC.
        let mut ext = extension.trim_start_matches('.');
        let lowercase;
        if ext.bytes().any(|b| b.is_ascii_uppercase()) {
            lowercase = ext.to_ascii_lowercase();
            ext = &lowercase;
        }
        Self::deserialize(value::StrDeserializer::<value::Error>::new(ext)).ok()
    }
}

fn office_error(named: Option<Format>) -> FliqError {
    match named {
        Some(Format::Docx | Format::Pptx | Format::Xlsx | Format::Odt) => FliqError::document(
            Code::OfficeUnreadable,
            "the Office file is password protected, damaged or in an older format",
        ),
        _ => FliqError::UnsupportedFormat,
    }
}

/// AVIF shares its container with HEIC, and some encoders write the generic
/// `mif1` as the main brand. The list of compatible brands tells them apart.
fn is_avif(header: &[u8]) -> bool {
    let size = header
        .first_chunk::<4>()
        .map_or(0, |size| u32::from_be_bytes(*size) as usize);
    let brands = &header[..size.min(header.len())];
    let avif = |brand: &[u8]| matches!(brand, b"avif" | b"avis");
    match brands.get(8..12) {
        Some(main) if avif(main) => true,
        Some(b"mif1" | b"msf1") => brands
            .get(16..)
            .is_some_and(|rest| rest.as_chunks::<4>().0.iter().any(|b| avif(b))),
        _ => false,
    }
}

pub fn detect(path: &Path) -> Result<Format> {
    let mut header = Vec::with_capacity(64);
    let mut file = File::open(path)?;
    (&file).take(64).read_to_end(&mut header)?;
    let named = path
        .extension()
        .and_then(|ext| ext.to_str())
        .and_then(Format::from_extension_str);
    // Excel saves "Unicode text" as UTF-16, where every other byte can be zero.
    let utf16 = named == Some(Format::Csv)
        && (header.starts_with(b"\xff\xfe") || header.starts_with(b"\xfe\xff"));
    let text = utf16 || !header.contains(&0);
    if header.starts_with(b"%PDF-") {
        return Ok(Format::Pdf);
    }
    // Office wraps password protected files in the container of older versions.
    if header.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        return Err(office_error(named));
    }
    if header.starts_with(b"PK\x03\x04") {
        file.rewind()?;
        let mut zip = zip::ZipArchive::new(file).map_err(|_| office_error(named))?;
        for (name, kind) in [
            ("word/document.xml", Format::Docx),
            ("ppt/presentation.xml", Format::Pptx),
            ("xl/workbook.xml", Format::Xlsx),
        ] {
            if zip.index_for_name(name).is_some() {
                return Ok(kind);
            }
        }
        if let Ok(entry) = zip.by_name("mimetype") {
            let mut mime = String::new();
            entry.take(128).read_to_string(&mut mime)?;
            if mime.trim() == "application/vnd.oasis.opendocument.text" {
                return Ok(Format::Odt);
            }
        }
        return Err(FliqError::UnsupportedFormat);
    }
    // A README may open with an inline <svg> badge; it is still Markdown.
    if named != Some(Format::Md)
        && (header.contains(&b'<') || header.starts_with(&[0xef, 0xbb, 0xbf]))
    {
        let initial_len = header.len();
        file.take(8192 - initial_len as u64)
            .read_to_end(&mut header)?;
        let text = String::from_utf8_lossy(&header);
        let mut root = text.trim_start_matches('\u{feff}').trim_start();
        while let Some(end) = if root.starts_with("<?") {
            Some("?>")
        } else if root.starts_with("<!--") {
            Some("-->")
        } else if root.starts_with("<!DOCTYPE") {
            Some(">")
        } else {
            None
        } {
            let Some((_, tail)) = root.split_once(end) else {
                break;
            };
            root = tail.trim_start();
        }
        if root
            .strip_prefix("<svg")
            .is_some_and(|s| s.starts_with([' ', '>', '\t', '\r', '\n', '/']))
        {
            return Ok(Format::Svg);
        }
        // Keep the same 64-byte signature window for all other formats.
        header.truncate(initial_len);
    }
    // Check container identifiers before generic MP4 and Matroska signatures.
    if header.get(4..8) == Some(b"ftyp") {
        if is_avif(&header) {
            return Ok(Format::Avif);
        }
        match header.get(8..12) {
            Some(b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1") => {
                return Ok(Format::Heic)
            }
            Some(b"qt  ") => return Ok(Format::Mov),
            Some(b"M4A " | b"M4B ") => return Ok(Format::M4a),
            Some(b"isom" | b"iso2" | b"mp41" | b"mp42" | b"M4V " | b"avc1") => {
                return Ok(Format::Mp4)
            }
            _ => {}
        }
    }
    if header.starts_with(b"\x1a\x45\xdf\xa3") {
        if header.windows(4).any(|bytes| bytes == b"webm") {
            return Ok(Format::Webm);
        }
        if header.windows(8).any(|bytes| bytes == b"matroska") {
            return Ok(Format::Mkv);
        }
    }
    if let Some(kind) = infer::get(&header) {
        // Markdown may open with raw HTML such as <p align=center> or a
        // comment. The extension is authoritative for text that looks like markup.
        if named == Some(Format::Md) && text && matches!(kind.extension(), "html" | "xml") {
            return Ok(Format::Md);
        }
        return Format::from_extension_str(kind.extension()).ok_or(FliqError::UnsupportedFormat);
    }
    if header.is_empty() && !matches!(named, None | Some(Format::Csv | Format::Md)) {
        return Err(FliqError::EmptyFile);
    }
    let format = named
        .filter(|format| {
            (format.is_picture() && !matches!(format, Format::Svg | Format::Heic | Format::Avif))
                || (matches!(format, Format::Csv | Format::Md) && text)
        })
        .ok_or(FliqError::UnsupportedFormat)?;
    // Plain-text formats have no signature, so only binary fallbacks warn.
    if !matches!(format, Format::Csv | Format::Md) {
        let text = crate::i18n::Translator::current();
        eprintln!(
            "{}: {}: {}",
            text.text("cli-warning"),
            path.display(),
            text.fill("cli-signature", &[("format", format.display_name().into())])
        );
    }
    Ok(format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Format::*;

    #[test]
    fn names_and_extensions() {
        for (format, name) in [
            (Png, "PNG"),
            (Jpeg, "JPEG"),
            (Webp, "WebP"),
            (Gif, "GIF"),
            (Bmp, "BMP"),
            (Tiff, "TIFF"),
            (Mp4, "MP4"),
            (Mov, "MOV"),
            (Mkv, "MKV"),
            (Avi, "AVI"),
            (Webm, "WebM"),
            (Wav, "WAV"),
            (Flac, "FLAC"),
            (M4a, "M4A"),
            (Ogg, "OGG"),
            (Mp3, "MP3"),
            (Md, "Markdown"),
            (Docx, "DOCX"),
            (Odt, "ODT"),
            (Pptx, "PPTX"),
            (Xlsx, "XLSX"),
            (Pdf, "PDF"),
            (Csv, "CSV"),
            (Svg, "SVG"),
            (Heic, "HEIC"),
            (Avif, "AVIF"),
            (Json, "JSON"),
            (Html, "HTML"),
            (Ico, "ICO"),
            (Txt, "TXT"),
        ] {
            assert_eq!(format.display_name(), name);
            assert_eq!(Format::from_extension_str(format.extension()), Some(format));
        }
        assert_eq!(Format::from_extension_str(".JPEG"), Some(Jpeg));
        assert_eq!(Format::from_extension_str("TIF"), Some(Tiff));
        assert_eq!(Format::from_extension_str(".JfIf"), Some(Jpeg));
        assert_eq!(Format::from_extension_str(".HeIF"), Some(Heic));
        assert_eq!(Format::from_extension_str(""), None);
        assert_eq!(Format::from_extension_str("exe"), None);
    }

    #[test]
    fn only_unknown_signatures_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.png");
        std::fs::write(&path, b"unknown").unwrap();
        assert_eq!(detect(&path).unwrap(), Png);
        std::fs::write(&path, b"%PDF-1.7").unwrap();
        assert_eq!(detect(&path).unwrap(), Pdf);
        std::fs::write(&path, b"PK\x03\x04broken").unwrap();
        assert!(matches!(detect(&path), Err(FliqError::UnsupportedFormat)));
    }

    fn detect_bytes(name: &str, bytes: &[u8]) -> Result<Format> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        detect(&path)
    }

    #[test]
    fn text_formats_follow_the_extension() {
        for markdown in [
            &b"# Title\n\nPlain *markdown* text.\n"[..],
            b"<p align=center>hi</p>\n\n# Title\n",
            b"<!-- note -->\n# Title\n",
            b"<div>\n<img src=\"logo.png\">\n</div>\n",
            b"<svg width=\"10\" height=\"10\"></svg>\n# Badge\n",
        ] {
            assert_eq!(detect_bytes("README.md", markdown).unwrap(), Md);
        }
        assert_eq!(
            detect_bytes("page.html", b"<p align=center>hi</p>").unwrap(),
            Html
        );
        assert_eq!(
            detect_bytes("data.csv", b"id,name\n00123,\"Izmir, TR\"\n").unwrap(),
            Csv
        );
        assert!(matches!(
            detect_bytes("binary.md", b"# Title\0\x01\x02"),
            Err(FliqError::UnsupportedFormat)
        ));
    }

    #[test]
    fn svg_roots_after_prologue() {
        let long = format!("<!--{}--><svg/>", "a".repeat(512));
        assert_eq!(detect_bytes("drawing.bin", long.as_bytes()).unwrap(), Svg);
        for svg in [
            &b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"/>"[..],
            b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\">\n</svg>",
            b"\xef\xbb\xbf<!-- drawing -->\n<!DOCTYPE svg>\n<svg\n width=\"4\"></svg>",
            b"\xef\xbb\xbf<?xml version=\"1.0\"?><!-- a --><!-- b --><svg>",
        ] {
            assert_eq!(detect_bytes("drawing.svg", svg).unwrap(), Svg);
        }
        assert_ne!(
            detect_bytes("drawing.svg", b"<svgfont></svgfont>").ok(),
            Some(Svg)
        );
    }

    #[test]
    fn heif_brands() {
        for (name, brand) in [
            ("photo.heic", b"heic"),
            ("photo.heif", b"mif1"),
            ("burst.heic", b"msf1"),
        ] {
            let mut bytes = vec![0, 0, 0, 0x18];
            bytes.extend_from_slice(b"ftyp");
            bytes.extend_from_slice(brand);
            bytes.extend_from_slice(&[0; 12]);
            assert_eq!(detect_bytes(name, &bytes).unwrap(), Heic);
        }
    }

    #[test]
    fn avif_brands() {
        for (main, compatible, expected) in [
            (b"avif", b"mif1miaf", Avif),
            (b"avis", b"msf1miaf", Avif),
            (b"mif1", b"miafavif", Avif),
            (b"mif1", b"miafheic", Heic),
        ] {
            let mut bytes = vec![0, 0, 0, 0x18];
            bytes.extend_from_slice(b"ftyp");
            bytes.extend_from_slice(main);
            bytes.extend_from_slice(&[0; 4]);
            bytes.extend_from_slice(compatible);
            // A brand that follows the box does not count.
            bytes.extend_from_slice(b"avif");
            assert_eq!(detect_bytes("photo.avif", &bytes).unwrap(), expected);
        }
        assert!(matches!(
            detect_bytes("notes.txt", b"plain text"),
            Err(FliqError::UnsupportedFormat)
        ));
    }

    #[test]
    fn office_containers() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        for (entry, body, kind) in [
            ("word/document.xml", &b"<w:document/>"[..], Docx),
            ("ppt/presentation.xml", b"<p:presentation/>", Pptx),
            ("xl/workbook.xml", b"<workbook/>", Xlsx),
            ("mimetype", b"application/vnd.oasis.opendocument.text", Odt),
        ] {
            // A misleading extension proves the container decides.
            let path = dir.path().join(format!("file-{}.zip", kind.extension()));
            let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file(entry, options).unwrap();
            zip.write_all(body).unwrap();
            zip.finish().unwrap();
            assert_eq!(detect(&path).unwrap(), kind);
        }
    }
}
