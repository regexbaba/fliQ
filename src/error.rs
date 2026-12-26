use crate::i18n::Translator;
use std::{collections::HashMap, fmt, io, path::Path, sync::OnceLock};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, FliqError>;

macro_rules! codes {
    ($($name:ident = $number:literal,)*) => {
        /// Stable reasons for a failed file. Numbers are public: never reuse or
        /// renumber one. assets/errors.json explains each to users.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum Code { $($name = $number,)* }

        impl Code {
            pub const ALL: &[Self] = &[$(Self::$name,)*];
        }
    };
}

codes! {
    // Files, folders and drives
    FileMissing = 101,
    AccessDenied = 102,
    FileInUse = 103,
    DiskFull = 104,
    WriteProtected = 105,
    PathInvalid = 106,
    CloudOffline = 107,
    DriveOffline = 108,
    ReadFailed = 109,
    SecurityBlocked = 110,
    NamesExhausted = 111,
    OtherIo = 199,
    // File types and limits
    UnsupportedFile = 201,
    NotAvailable = 202,
    EmptyFile = 203,
    SizeLimit = 204,
    Dimensions = 205,
    // Images
    ImageDamaged = 301,
    ImageVariant = 302,
    AnimationRefused = 303,
    ImageEncode = 304,
    ProfileInvalid = 305,
    SvgInvalid = 306,
    HeicFailed = 307,
    SvgLinked = 308,
    // Documents
    PdfDamaged = 401,
    PdfLocked = 402,
    PageSelection = 403,
    PdfPages = 405,
    PdfFailed = 406,
    MergeCount = 407,
    CsvUnreadable = 408,
    SheetTooLarge = 409,
    WorkbookUnreadable = 410,
    SheetWrite = 411,
    OfficeUnreadable = 412,
    HelperFailed = 413,
    HelperNoOutput = 414,
    HelperTimeout = 415,
    PdfTooLarge = 416,
    PdfPassword = 417,
    NoText = 418,
    // Video and audio
    MediaUnreadable = 501,
    NoAudio = 502,
    NoVideo = 503,
    NoEncoder = 504,
    FrameTooLarge = 505,
    UnknownDuration = 506,
    MediaFailed = 507,
    MediaEmpty = 508,
    MediaMemory = 509,
    // Optional tools
    ToolMissing = 601,
    HeifMissing = 602,
    DownloadFailed = 603,
    ComponentInvalid = 604,
    ExtractFailed = 605,
    ConsentNeeded = 606,
    PdfEngineLoad = 607,
    ToolStart = 608,
    WindowsOnly = 609,
    OcrMissing = 610,
    // The application itself
    Cancelled = 901,
    QueueFailed = 902,
    Internal = 903,
    OutOfMemory = 904,
    MenuSetup = 905,
    ActionExpired = 906,
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FQ-{}", *self as u16)
    }
}

impl Code {
    /// The title in assets/errors.json, the same words as on the website.
    pub(crate) fn title(self, locale: &str) -> &'static str {
        #[derive(serde::Deserialize)]
        struct Help {
            groups: Vec<Group>,
        }
        #[derive(serde::Deserialize)]
        struct Group {
            codes: Vec<Entry>,
        }
        #[derive(serde::Deserialize)]
        struct Entry {
            code: String,
            en: Text,
            tr: Text,
        }
        #[derive(serde::Deserialize)]
        struct Text {
            title: String,
        }
        static TITLES: OnceLock<HashMap<String, (String, String)>> = OnceLock::new();
        let titles = TITLES.get_or_init(|| {
            serde_json::from_str::<Help>(include_str!("../assets/errors.json"))
                .map(|help| help.groups)
                .unwrap_or_default()
                .into_iter()
                .flat_map(|group| group.codes)
                .map(|entry| (entry.code, (entry.en.title, entry.tr.title)))
                .collect()
        });
        match titles.get(&self.to_string()) {
            Some((_, tr)) if locale == "tr" => tr,
            Some((en, _)) => en,
            None => "",
        }
    }

    /// The title covers several causes, so the original text tells more.
    fn needs_detail(self) -> bool {
        matches!(
            self,
            Self::OtherIo
                | Self::ImageVariant
                | Self::ImageEncode
                | Self::SvgInvalid
                | Self::HeicFailed
                | Self::PdfFailed
                | Self::CsvUnreadable
                | Self::SheetWrite
                | Self::HelperFailed
                | Self::MediaFailed
                | Self::DownloadFailed
                | Self::ToolStart
                | Self::Internal
                | Self::QueueFailed
                | Self::MenuSetup
        )
    }
}

/// The page that explains each code and how to fix it.
pub fn help_url(language: &str, code: Option<Code>) -> String {
    let language = if language == "tr" { "tr" } else { "en" };
    let mut url = format!("https://fliqconvert.vercel.app/{language}/errors");
    if let Some(code) = code {
        url.push_str(&format!("#{code}"));
    }
    url
}

/// A message that carries the reason it was created for.
#[derive(Clone, Debug)]
pub struct Detail {
    code: Code,
    text: String,
}

impl fmt::Display for Detail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

#[derive(Debug, Error)]
pub enum FliqError {
    #[error("unknown or invalid image profile")]
    InvalidProfile,
    #[error("document conversion failed: {0}")]
    Document(Detail),
    #[error("Install {0} from {1} and retry.")]
    MissingTool(&'static str, &'static str),
    #[error("{0} exceeded the 120 second timeout")]
    Timeout(&'static str),
    #[error("media operation failed: {0}")]
    Media(Detail),
    #[error("media operation failed: FFmpeg memory budget reached (520 MB)")]
    MediaMemoryLimit,
    #[error("{0} could not start: {1}")]
    Start(&'static str, #[source] io::Error),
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
    #[error("this conversion or action is not available for {0} files")]
    UnsupportedOperation(&'static str),
    #[error("the file is empty")]
    EmptyFile,
    #[error("I/O operation failed: {0}")]
    Io(#[from] io::Error),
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
    /// One file of a group that is combined or merged.
    #[error("{0}: {1}")]
    InFile(String, #[source] Box<FliqError>),
}

impl FliqError {
    pub(crate) fn document(code: Code, text: impl Into<String>) -> Self {
        let text = text.into();
        Self::Document(Detail { code, text })
    }

    #[cfg(any(windows, test))]
    pub(crate) fn media(code: Code, text: impl Into<String>) -> Self {
        let text = text.into();
        Self::Media(Detail { code, text })
    }

    /// The error itself, without the name of the file in a group.
    #[cfg(any(windows, test))]
    pub(crate) fn root(&self) -> &Self {
        match self {
            Self::InFile(_, error) => error.root(),
            error => error,
        }
    }

    /// Separate a file type fliQ does not know from a known type that does not
    /// support the request.
    pub(crate) fn for_file(self, path: &Path) -> Self {
        match self {
            Self::UnsupportedFormat => match crate::formats::detect(path) {
                Ok(format) => Self::UnsupportedOperation(format.display_name()),
                Err(error) => error,
            },
            error => error,
        }
    }

    pub(crate) fn in_group(self, path: &Path) -> Self {
        let name = path.file_name().unwrap_or(path.as_os_str());
        Self::InFile(
            name.to_string_lossy().into_owned(),
            Box::new(self.for_file(path)),
        )
    }

    pub fn code(&self) -> Code {
        match self {
            Self::Document(detail) | Self::Media(detail) => detail.code,
            Self::InFile(_, error) => error.code(),
            Self::Io(error) => io_code(error),
            Self::Image(error) => image_code(error),
            Self::Webp(error) => webp_code(*error),
            Self::InvalidProfile => Code::ProfileInvalid,
            Self::MissingTool(name, _) if name.starts_with("HEIF") => Code::HeifMissing,
            Self::MissingTool(..) => Code::ToolMissing,
            Self::Timeout(_) => Code::HelperTimeout,
            Self::MediaMemoryLimit => Code::MediaMemory,
            Self::Start(..) => Code::ToolStart,
            Self::Cancelled => Code::Cancelled,
            Self::InvalidMap(_) | Self::MapJson(_) | Self::Pool(_) => Code::Internal,
            Self::Ipc(_) => Code::QueueFailed,
            Self::InvalidAction => Code::ActionExpired,
            Self::MenuConflict(_) | Self::InvalidAppImage | Self::MissingShellBinary(_) => {
                Code::MenuSetup
            }
            Self::InvalidExecutablePath => Code::PathInvalid,
            Self::WindowsOnly => Code::WindowsOnly,
            Self::UnsupportedFormat => Code::UnsupportedFile,
            Self::UnsupportedOperation(_) => Code::NotAvailable,
            Self::EmptyFile => Code::EmptyFile,
            Self::Container(_) | Self::Png(_) => Code::ImageDamaged,
            Self::AnimatedWebp | Self::AnimatedImage => Code::AnimationRefused,
            Self::SizeLimit => Code::SizeLimit,
            Self::InvalidDimensions => Code::Dimensions,
            Self::OutputNamesExhausted => Code::NamesExhausted,
        }
    }

    /// The message for the user. The log keeps the English text of `Display`,
    /// which carries more technical detail for problem reports.
    pub fn message(&self, locale: &str) -> String {
        let t = Translator::new(locale);
        let code = self.code();
        match self {
            Self::InFile(name, error) => format!("{name}: {}", error.message(locale)),
            Self::MissingTool(tool, url) => t.fill(
                "error-install",
                &[("tool", (*tool).into()), ("url", (*url).into())],
            ),
            Self::UnsupportedOperation(format) => {
                t.fill("error-operation", &[("format", (*format).into())])
            }
            Self::Start(tool, _) => t.fill("error-start", &[("tool", (*tool).into())]),
            Self::Timeout(tool) => t.fill("error-timeout", &[("tool", (*tool).into())]),
            // Windows words these in its own language, whatever fliQ uses.
            Self::Io(_) | Self::Image(image::ImageError::IoError(_)) if code != Code::OtherIo => {
                code.title(t.locale()).into()
            }
            _ if t.locale() == "en" => self.to_string(),
            _ if code.needs_detail() => {
                let detail = match self {
                    Self::Document(detail) | Self::Media(detail) => detail.to_string(),
                    error => error.to_string(),
                };
                format!("{}: {detail}", code.title(t.locale()))
            }
            _ => code.title(t.locale()).into(),
        }
    }

    /// The message for the user followed by its code.
    pub fn explain(&self, locale: &str) -> String {
        format!("{} ({})", self.message(locale), self.code())
    }

    /// The technical message followed by its code, as the log shows it.
    pub(crate) fn report(&self) -> String {
        format!("{self} ({})", self.code())
    }
}

fn webp_code(error: webp::WebPEncodingError) -> Code {
    use webp::WebPEncodingError::*;
    match error {
        VP8_ENC_ERROR_BAD_DIMENSION
        | VP8_ENC_ERROR_PARTITION0_OVERFLOW
        | VP8_ENC_ERROR_PARTITION_OVERFLOW
        | VP8_ENC_ERROR_FILE_TOO_BIG => Code::Dimensions,
        VP8_ENC_ERROR_OUT_OF_MEMORY | VP8_ENC_ERROR_BITSTREAM_OUT_OF_MEMORY => Code::OutOfMemory,
        _ => Code::ImageEncode,
    }
}

fn image_code(error: &image::ImageError) -> Code {
    use image::ImageError;
    match error {
        ImageError::Decoding(_) => Code::ImageDamaged,
        ImageError::Encoding(_) => Code::ImageEncode,
        ImageError::Parameter(_) | ImageError::Limits(_) => Code::Dimensions,
        ImageError::Unsupported(_) => Code::ImageVariant,
        // Decoders report a picture that ends early as an I/O error.
        ImageError::IoError(error) => match io_code(error) {
            Code::ReadFailed | Code::OtherIo if error.raw_os_error().is_none() => {
                Code::ImageDamaged
            }
            code => code,
        },
    }
}

fn io_code(error: &io::Error) -> Code {
    use io::ErrorKind;
    #[cfg(windows)]
    if let Some(code) = error.raw_os_error().and_then(windows_code) {
        return code;
    }
    match error.kind() {
        ErrorKind::NotFound => Code::FileMissing,
        ErrorKind::PermissionDenied => Code::AccessDenied,
        ErrorKind::ResourceBusy | ErrorKind::ExecutableFileBusy => Code::FileInUse,
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => {
            Code::DiskFull
        }
        ErrorKind::ReadOnlyFilesystem => Code::WriteProtected,
        ErrorKind::InvalidFilename => Code::PathInvalid,
        ErrorKind::HostUnreachable
        | ErrorKind::NetworkUnreachable
        | ErrorKind::NetworkDown
        | ErrorKind::StaleNetworkFileHandle => Code::DriveOffline,
        ErrorKind::UnexpectedEof | ErrorKind::InvalidData => Code::ReadFailed,
        ErrorKind::OutOfMemory => Code::OutOfMemory,
        _ => Code::OtherIo,
    }
}

/// System error codes that std reports under a broader kind or none at all.
#[cfg(windows)]
fn windows_code(error: i32) -> Option<Code> {
    Some(match error {
        // Sharing and lock violations.
        32 | 33 => Code::FileInUse,
        39 | 112 => Code::DiskFull,
        19 => Code::WriteProtected,
        111 | 123 | 161 | 206 => Code::PathInvalid,
        225 | 226 => Code::SecurityBlocked,
        23 | 1117 | 1392 => Code::ReadFailed,
        15 | 21 | 53 | 55 | 59 | 64 | 67 | 121 | 1167 | 1231 => Code::DriveOffline,
        // ERROR_CLOUD_FILE_*, raised by OneDrive and similar providers.
        358 | 362..=366 | 374..=383 | 386..=398 | 404 | 426 | 434 | 475 => Code::CloudOffline,
        8 | 14 | 1455 => Code::OutOfMemory,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(serde::Deserialize)]
    struct Help {
        groups: Vec<Group>,
    }
    #[derive(serde::Deserialize)]
    struct Group {
        title: BTreeMap<String, String>,
        codes: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        code: String,
        en: Text,
        tr: Text,
    }
    #[derive(serde::Deserialize)]
    struct Text {
        title: String,
        cause: String,
        fix: Vec<String>,
    }

    #[test]
    fn every_code_is_explained_once_in_both_languages() {
        let help: Help = serde_json::from_str(include_str!("../assets/errors.json")).unwrap();
        let mut documented = Vec::new();
        for group in &help.groups {
            assert!(!group.title["en"].is_empty() && !group.title["tr"].is_empty());
            for entry in &group.codes {
                for text in [&entry.en, &entry.tr] {
                    assert!(!text.title.is_empty(), "{}", entry.code);
                    assert!(!text.cause.is_empty(), "{}", entry.code);
                    assert!(!text.fix.is_empty(), "{}", entry.code);
                    assert!(text.fix.iter().all(|step| !step.is_empty()));
                }
                documented.push(entry.code.clone());
            }
        }
        let known: Vec<_> = Code::ALL.iter().map(ToString::to_string).collect();
        assert_eq!(documented, known);
    }

    #[test]
    fn io_errors_are_separated_by_cause() {
        for (kind, code) in [
            (io::ErrorKind::NotFound, Code::FileMissing),
            (io::ErrorKind::PermissionDenied, Code::AccessDenied),
            (io::ErrorKind::StorageFull, Code::DiskFull),
            (io::ErrorKind::UnexpectedEof, Code::ReadFailed),
            (io::ErrorKind::Other, Code::OtherIo),
        ] {
            assert_eq!(FliqError::from(io::Error::from(kind)).code(), code);
        }
        #[cfg(windows)]
        for (raw, code) in [
            (2, Code::FileMissing),
            (3, Code::FileMissing),
            (5, Code::AccessDenied),
            (32, Code::FileInUse),
            (112, Code::DiskFull),
            (206, Code::PathInvalid),
            (225, Code::SecurityBlocked),
            (362, Code::CloudOffline),
            (395, Code::CloudOffline),
            (53, Code::DriveOffline),
        ] {
            let error = FliqError::from(io::Error::from_raw_os_error(raw));
            assert_eq!(error.code(), code, "{raw}");
        }
    }

    #[test]
    fn image_errors_tell_damage_from_file_access() {
        let image = |error| FliqError::from(image::ImageError::IoError(error)).code();
        let short = io::Error::from(io::ErrorKind::UnexpectedEof);
        assert_eq!(image(short), Code::ImageDamaged);
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(image(denied), Code::AccessDenied);
        assert_eq!(
            FliqError::Webp(webp::WebPEncodingError::VP8_ENC_ERROR_BAD_DIMENSION).code(),
            Code::Dimensions
        );
    }

    #[test]
    fn a_group_keeps_the_file_name_and_the_code() {
        let error = FliqError::EmptyFile.in_group(Path::new("folder/photo.png"));
        assert_eq!(error.report(), "photo.png: the file is empty (FQ-203)");
        assert!(matches!(error.root(), FliqError::EmptyFile));
    }

    #[test]
    fn messages_follow_the_language_and_keep_useful_detail() {
        let missing = || FliqError::from(io::Error::from(io::ErrorKind::NotFound));
        for (error, en, tr) in [
            (missing(), "File not found", "Dosya bulunamadı"),
            (FliqError::EmptyFile, "the file is empty", "Dosya boş"),
            (
                FliqError::EmptyFile.in_group(Path::new("a/b.png")),
                "b.png: the file is empty",
                "b.png: Dosya boş",
            ),
            (
                FliqError::UnsupportedOperation("PNG"),
                "this conversion or action is not available for PNG files",
                "Bu dönüştürme veya işlem PNG dosyalarında kullanılamıyor",
            ),
            (
                FliqError::MissingTool("Pandoc", "https://pandoc.org"),
                "Install Pandoc from https://pandoc.org and retry.",
                "Pandoc gerekli. https://pandoc.org adresinden kurup yeniden deneyin.",
            ),
            (
                FliqError::media(Code::MediaFailed, "Conversion failed!"),
                "media operation failed: Conversion failed!",
                "FFmpeg dosyayı dönüştüremedi: Conversion failed!",
            ),
        ] {
            assert_eq!(error.message("en"), en);
            assert_eq!(error.message("tr-TR"), tr);
        }
        assert_eq!(FliqError::EmptyFile.explain("tr"), "Dosya boş (FQ-203)");
        for code in Code::ALL {
            assert!(!code.title("en").is_empty() && !code.title("tr").is_empty());
        }
    }

    #[test]
    fn help_links_select_the_language_and_code() {
        assert_eq!(
            help_url("tr", Some(Code::FileInUse)),
            "https://fliqconvert.vercel.app/tr/errors#FQ-103"
        );
        assert!(help_url("de", None).ends_with("/en/errors"));
    }
}
