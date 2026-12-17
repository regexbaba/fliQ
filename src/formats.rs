use crate::error::{FliqError, Result};
use std::{fs::File, io::Read, path::Path};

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
    Ico,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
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
            Self::Ico => "ICO",
        }
    }

    pub fn from_extension_str(extension: &str) -> Option<Self> {
        match extension
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => Some(Self::Png),
            "jpeg" | "jpg" | "jfif" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "gif" => Some(Self::Gif),
            "bmp" => Some(Self::Bmp),
            "tif" | "tiff" => Some(Self::Tiff),
            "ico" => Some(Self::Ico),
            _ => None,
        }
    }
}

pub fn detect(path: &Path) -> Result<Format> {
    let mut header = Vec::with_capacity(64);
    File::open(path)?.take(64).read_to_end(&mut header)?;
    if let Some(kind) = infer::get(&header) {
        return Format::from_extension_str(kind.extension()).ok_or(FliqError::UnsupportedFormat);
    }
    let format = path
        .extension()
        .and_then(|ext| ext.to_str())
        .and_then(Format::from_extension_str)
        .ok_or(FliqError::UnsupportedFormat)?;
    eprintln!(
        "warning: {}: unknown signature, assuming {} from the extension",
        path.display(),
        format.display_name()
    );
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
            (Ico, "ICO"),
        ] {
            assert_eq!(format.display_name(), name);
            assert_eq!(Format::from_extension_str(format.extension()), Some(format));
        }
        assert_eq!(Format::from_extension_str(".JPEG"), Some(Jpeg));
        assert_eq!(Format::from_extension_str("TIF"), Some(Tiff));
        assert_eq!(Format::from_extension_str("txt"), None);
    }

    #[test]
    fn only_unknown_signatures_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.png");
        std::fs::write(&path, b"unknown").unwrap();
        assert_eq!(detect(&path).unwrap(), Png);
        std::fs::write(&path, b"%PDF-1.7").unwrap();
        assert!(matches!(detect(&path), Err(FliqError::UnsupportedFormat)));
    }
}
