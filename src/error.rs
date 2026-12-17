use thiserror::Error;

pub type Result<T> = std::result::Result<T, FliqError>;

#[derive(Debug, Error)]
pub enum FliqError {
    #[error("invalid conversion map: {0}")]
    InvalidMap(String),
    #[error("invalid JSON: {0}")]
    MapJson(#[from] serde_json::Error),
    #[error("could not create conversion pool: {0}")]
    Pool(#[from] rayon::ThreadPoolBuildError),
    #[error("queue communication failed: {0}")]
    Ipc(String),
    #[error("invalid or expired folder action")]
    InvalidAction,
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
    #[error("invalid image container: {0}")]
    Container(#[from] img_parts::Error),
    #[error("PNG optimisation failed: {0}")]
    Png(#[from] oxipng::PngError),
    #[error("animated WebP compression is not supported")]
    AnimatedWebp,
    #[error("invalid or unsupported image dimensions")]
    InvalidDimensions,
    #[error("WebP encoding failed: {0:?}")]
    Webp(webp::WebPEncodingError),
    #[error("no output name available through suffix (999)")]
    OutputNamesExhausted,
}
