use thiserror::Error;

pub type Result<T> = std::result::Result<T, FliqError>;

#[derive(Debug, Error)]
pub enum FliqError {
    #[error("unknown or invalid image profile")]
    InvalidProfile,
    #[error("document conversion failed: {0}")]
    Document(String),
    #[error("Install {0} from {1} and retry.")]
    MissingTool(&'static str, &'static str),
    #[error("{0} exceeded the 120 second timeout")]
    Timeout(&'static str),
    #[error("media operation failed: {0}")]
    Media(String),
    #[error("media operation failed: FFmpeg memory budget reached (520 MB)")]
    MediaMemoryLimit,
    #[error("cancelled")]
    Cancelled,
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
    #[error("cannot safely replace an existing menu file or link: {0}")]
    MenuConflict(std::path::PathBuf),
    #[error("invalid characters in the executable path")]
    InvalidExecutablePath,
    #[error("cannot register a temporary AppImage mount without a persistent APPIMAGE path")]
    InvalidAppImage,
    #[error("menu converter is missing or not executable: {0}")]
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
    #[error("animated images cannot be resized or fitted without losing frames")]
    AnimatedImage,
    #[error("cannot meet the file size limit without excessive quality or resolution loss")]
    SizeLimit,
    #[error("invalid or unsupported image dimensions")]
    InvalidDimensions,
    #[error("WebP encoding failed: {0:?}")]
    Webp(webp::WebPEncodingError),
    #[error("no output name available through suffix (999)")]
    OutputNamesExhausted,
}
