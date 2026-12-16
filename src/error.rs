use thiserror::Error;

pub type Result<T> = std::result::Result<T, FliqError>;

#[derive(Debug, Error)]
pub enum FliqError {
    #[error("invalid conversion map: {0}")]
    InvalidMap(String),
    #[error("could not parse the conversion map: {0}")]
    MapJson(#[from] serde_json::Error),
    #[error("the executable path contains invalid Unicode")]
    InvalidExecutablePath,
    #[error("cannot register the Explorer menu without {0}")]
    MissingShellBinary(std::path::PathBuf),
    #[error("Explorer registration requires Windows")]
    WindowsOnly,
    #[error("unsupported format")]
    UnsupportedFormat,
    #[error("I/O operation failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("image processing failed: {0}")]
    Image(#[from] image::ImageError),
    #[error("WebP encoding failed: {0:?}")]
    Webp(webp::WebPEncodingError),
    #[error("no output name available through suffix (999)")]
    OutputNamesExhausted,
}
