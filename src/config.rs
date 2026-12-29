use crate::{
    convert::{image::ImageOptions, Action},
    error::Result,
    formats::Format,
    i18n, log,
};
use directories::BaseDirs;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum VideoQuality {
    Small,
    #[default]
    Balanced,
    High,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PerformanceMode {
    Eco,
    #[default]
    Balanced,
    Performance,
}

/// Colours of the Settings window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<crate::profiles::Profile>,
    #[serde(skip)]
    pub active_profile: Option<crate::profiles::Profile>,
    pub jpeg_quality: u8,
    pub jpeg_background: String,
    pub webp_quality: u8,
    pub webp_lossless: bool,
    pub resize: String,
    pub video_quality: crate::config::VideoQuality,
    pub video_target_kb: u32,
    pub pdf_pages: String,
    pub target_kb: u32,
    pub compress_jpeg_quality: u8,
    pub performance_mode: PerformanceMode,
    pub max_threads: usize,
    pub notifications: bool,
    pub language: String,
    pub theme: Theme,
    pub adaptive_ordering: bool,
    /// Actions left out of the menu, for every extension. `profile` stands for
    /// all image profiles. The CLI still runs them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_actions: Vec<Action>,
    /// Enabled conversion targets per source extension, in menu order.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub formats: BTreeMap<String, Vec<String>>,
}

impl Default for Config {
    fn default() -> Self {
        let image = ImageOptions::default();
        Self {
            profiles: vec![],
            active_profile: None,
            jpeg_quality: image.jpeg_quality,
            jpeg_background: "#ffffff".into(),
            webp_quality: image.webp_quality,
            webp_lossless: image.webp_lossless,
            resize: image.resize.to_string(),
            video_quality: image.video_quality,
            video_target_kb: image.video_target_kb,
            pdf_pages: image.pdf_pages,
            target_kb: image.target_kb,
            compress_jpeg_quality: 82,
            performance_mode: PerformanceMode::default(),
            max_threads: 0,
            notifications: true,
            language: "en".into(),
            theme: Theme::default(),
            adaptive_ordering: true,
            hidden_actions: vec![],
            formats: BTreeMap::new(),
        }
    }
}

/// The roaming fliQ folder holding config.toml and usage.json.
///
/// `APPDATA` wins when set, which also keeps subprocess tests inside their
/// temporary directory on every platform.
pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| BaseDirs::new().map(|d| d.config_dir().to_owned()))
        .map(|base| base.join("fliQ"))
}

pub fn path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("config.toml"))
}

/// Replace `path` atomically so a crash never leaves a truncated file.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(data)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

impl Config {
    pub fn load() -> Self {
        let Some(path) = path() else {
            log::report("warning: roaming configuration directory unavailable, using defaults");
            return Self::default();
        };
        Self::load_with(&path, system_language(), log::report)
    }

    /// Whether a change from `other` alters the Explorer menu.
    pub fn same_menu(&self, other: &Self) -> bool {
        let parts = |c: &Self| {
            let limits = (c.target_kb, c.video_target_kb);
            (
                (c.language.clone(), c.adaptive_ordering, c.formats.clone()),
                (c.resize.clone(), c.pdf_pages.clone(), limits),
                (c.profiles.clone(), c.hidden_actions.clone()),
            )
        };
        parts(self) == parts(other)
    }

    pub fn load_from(path: &Path, warn: impl FnMut(&str)) -> Self {
        Self::load_with(path, "en", warn)
    }

    /// `language` applies only when this creates the file.
    fn load_with(path: &Path, language: &str, mut warn: impl FnMut(&str)) -> Self {
        let mut config = Self::default();
        let data = match read_or_create(path, language) {
            Ok(data) => data,
            Err(err) => {
                warn(&format!(
                    "warning: could not load config.toml: {err}, using defaults"
                ));
                return config;
            }
        };
        let Ok(mut table) = toml::from_str::<toml::Table>(data.trim_start_matches('\u{feff}'))
        else {
            warn("warning: invalid TOML in config.toml, using defaults");
            return config;
        };
        macro_rules! read {
            ($key:ident,$ty:ty,$valid:expr) => {
                if let Some(value) = table.remove(stringify!($key)) {
                    match value.try_into::<$ty>() {
                        Ok(v) if ($valid)(&v) => config.$key = v,
                        _ => warn(concat!(
                            "warning: invalid ",
                            stringify!($key),
                            " in config.toml, using default"
                        )),
                    }
                }
            };
        }
        let quality = |q: &u8| (1..=100).contains(q);
        read!(
            profiles,
            Vec<crate::profiles::Profile>,
            crate::profiles::valid
        );
        read!(jpeg_quality, u8, quality);
        read!(jpeg_background, String, |s: &String| {
            crate::convert::exact::parse_color(s).is_ok()
        });
        read!(webp_quality, u8, |q: &u8| *q <= 100);
        read!(compress_jpeg_quality, u8, quality);
        read!(resize, String, |s: &String| s
            .parse::<crate::convert::size::Resize>()
            .is_ok());
        read!(video_quality, VideoQuality, |_: &VideoQuality| true);
        read!(video_target_kb, u32, |v: &u32| (1..=10_000_000).contains(v));
        read!(pdf_pages, String, |v: &String| {
            crate::documents::edit::ranges(v, 65535).is_ok()
        });
        read!(target_kb, u32, |v: &u32| (1..=1_000_000).contains(v));
        if let Ok(size) = config.resize.parse::<crate::convert::size::Resize>() {
            config.resize = size.to_string();
        }
        read!(webp_lossless, bool, |_: &bool| true);
        read!(performance_mode, PerformanceMode, |_: &PerformanceMode| {
            true
        });
        read!(max_threads, usize, |_: &usize| true);
        read!(notifications, bool, |_: &bool| true);
        read!(theme, Theme, |_: &Theme| true);
        read!(adaptive_ordering, bool, |_: &bool| true);
        read!(language, String, |code: &String| {
            let primary = code.trim().split(['-', '_']).next().unwrap_or_default();
            i18n::SUPPORTED_LOCALES
                .iter()
                .any(|l| l.eq_ignore_ascii_case(primary))
        });
        config.language = i18n::normalize_locale(&config.language).to_owned();
        if let Some(value) = table.remove("hidden_actions") {
            match value {
                toml::Value::Array(items) => config.hidden_actions = read_actions(items, &mut warn),
                _ => warn("warning: invalid hidden_actions in config.toml, using default"),
            }
        }
        if let Some(value) = table.remove("formats") {
            match value {
                toml::Value::Table(formats) => config.formats = read_formats(formats, &mut warn),
                _ => warn("warning: invalid formats in config.toml, using default"),
            }
        }
        config
    }

    pub fn save(&self) -> Result<()> {
        let path = path().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "roaming configuration directory unavailable",
            )
        })?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if !crate::profiles::valid(&self.profiles) {
            return Err(crate::error::FliqError::InvalidProfile);
        }
        let data = toml::to_string(self).map_err(io::Error::other)?;
        write_atomic(path, data.as_bytes())?;
        Ok(())
    }

    pub fn threads(&self, available: usize) -> usize {
        if self.max_threads == 0 {
            available
        } else {
            self.max_threads.min(available)
        }
    }
}

/// Keep known actions once each, so a file from a newer version still works.
fn read_actions(items: Vec<toml::Value>, warn: &mut impl FnMut(&str)) -> Vec<Action> {
    let mut actions = Vec::new();
    for item in items {
        match item.try_into::<Action>() {
            Ok(action) if actions.contains(&action) => {}
            Ok(action) => actions.push(action),
            Err(_) => warn("warning: unknown action in config.toml hidden_actions, ignoring"),
        }
    }
    actions
}

/// Keep valid `extension = ["target", ...]` entries, canonicalized and deduplicated.
fn read_formats(
    formats: toml::Table,
    warn: &mut impl FnMut(&str),
) -> BTreeMap<String, Vec<String>> {
    let mut result = BTreeMap::new();
    for (ext, value) in formats {
        let Some(source) = Format::from_extension_str(&ext) else {
            warn(&format!(
                "warning: unknown extension {ext} in config.toml formats, ignoring"
            ));
            continue;
        };
        let toml::Value::Array(items) = value else {
            warn(&format!(
                "warning: invalid formats.{ext} in config.toml, ignoring"
            ));
            continue;
        };
        let mut targets: Vec<String> = Vec::new();
        for item in items {
            match item.as_str().and_then(Format::from_extension_str) {
                Some(target) if target != source => {
                    let target = target.extension().to_owned();
                    if !targets.contains(&target) {
                        targets.push(target);
                    }
                }
                _ => warn(&format!(
                    "warning: invalid target in formats.{ext} in config.toml, ignoring"
                )),
            }
        }
        result.insert(source.extension().to_owned(), targets);
    }
    result
}

/// The language for a new installation. Tests always start in English.
fn system_language() -> &'static str {
    #[cfg(windows)]
    if std::env::var_os("FLIQ_TEST_SESSION").is_none() {
        // SAFETY: no arguments and no memory to release.
        return language_of(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() });
    }
    "en"
}

/// The low ten bits of a Windows language identifier name the language, the
/// others its region.
#[cfg(windows)]
fn language_of(id: u16) -> &'static str {
    const TURKISH: u16 = 0x1f;
    if id & 0x3ff == TURKISH {
        "tr"
    } else {
        "en"
    }
}

fn read_or_create(path: &Path, language: &str) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        other => return other,
    }
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let defaults = Config {
        language: language.into(),
        ..Config::default()
    };
    let defaults = toml::to_string(&defaults).map_err(io::Error::other)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(defaults.as_bytes())?;
    match temp.persist_noclobber(path) {
        Ok(_) => Ok(defaults),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => fs::read_to_string(path),
        Err(e) => Err(e.error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_menu_settings_count_as_a_menu_change() {
        let base = Config::default();
        let quality = Config {
            jpeg_quality: 50,
            notifications: false,
            ..base.clone()
        };
        assert!(base.same_menu(&quality));
        for changed in [
            Config {
                language: "tr".into(),
                ..base.clone()
            },
            Config {
                target_kb: 2000,
                ..base.clone()
            },
            Config {
                resize: "50%".into(),
                ..base.clone()
            },
        ] {
            assert!(!base.same_menu(&changed));
        }
    }

    #[test]
    fn missing_creates_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fliQ/config.toml");
        assert_eq!(
            Config::load_from(&path, |s| panic!("{s}")),
            Config::default()
        );
        let data = fs::read_to_string(path).unwrap();
        assert!(data.contains("compress_jpeg_quality = 82"));
        assert!(data.contains("language = \"en\""));
        assert!(data.contains("theme = \"dark\""));
        assert!(data.contains("adaptive_ordering = true"));
        assert!(!data.contains("formats"));
        assert!(data.contains("target_kb = 1000"));
        assert!(data.contains("resize = \"1920x1080\""));
        assert!(data.contains("performance_mode = \"balanced\""));
        assert!(data.contains("jpeg_background = \"#ffffff\""));
        assert_eq!(data.lines().count(), 16);
        assert_eq!(Config::default().threads(4), 4);
    }
    #[test]
    fn the_windows_language_applies_only_to_a_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let load = |language| Config::load_with(&path, language, |s| panic!("{s}")).language;
        assert_eq!(load("tr"), "tr");
        // The saved choice stays, whatever Windows uses later.
        assert_eq!(load("en"), "tr");
        // A file from an earlier version keeps the earlier default.
        fs::write(&path, "jpeg_quality = 80").unwrap();
        assert_eq!(load("tr"), "en");
        #[cfg(windows)]
        for (id, language) in [(0x041f, "tr"), (0x0409, "en"), (0x0407, "en"), (0, "en")] {
            assert_eq!(language_of(id), language);
        }
    }
    #[test]
    fn partial_ignores_unknown_and_caps_threads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "max_threads = 3\nfuture = 9\nnotifications = false").unwrap();
        let cfg = Config::load_from(&path, |s| panic!("{s}"));
        assert_eq!(cfg.threads(2), 2);
        assert_eq!(cfg.threads(8), 3);
        assert!(!cfg.notifications);
        assert_eq!(cfg.jpeg_quality, 90);
        assert_eq!(cfg.jpeg_background, "#ffffff");
        assert_eq!(cfg.language, "en");
        assert!(cfg.adaptive_ordering);
    }
    #[test]
    fn jpeg_background_accepts_only_hex_colors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        for (value, expected) in [
            ("#aBc123", "#aBc123"),
            ("#fff", "#ffffff"),
            ("crop", "#ffffff"),
        ] {
            fs::write(&path, format!("jpeg_quality=60\njpeg_background='{value}'")).unwrap();
            let cfg = Config::load_from(&path, |_| {});
            assert_eq!(cfg.jpeg_quality, 60);
            assert_eq!(cfg.jpeg_background, expected);
        }
    }

    #[test]
    fn bad_values_preserve_valid_keys_and_original_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let raw="jpeg_quality=101\nwebp_quality=67\nnotifications=5\nmax_threads=-1\nperformance_mode='unknown'\ntheme='pink'\ncompress_jpeg_quality=0";
        fs::write(&path, raw).unwrap();
        let mut warnings = Vec::new();
        let cfg = Config::load_from(&path, |s| warnings.push(s.to_owned()));
        assert_eq!(warnings.len(), 6);
        assert_eq!(
            cfg,
            Config {
                webp_quality: 67,
                ..Config::default()
            }
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        fs::write(&path, "broken = [").unwrap();
        assert_eq!(
            Config::load_from(&path, |s| warnings.push(s.to_owned())),
            Config::default()
        );
        assert_eq!(warnings.len(), 7);
    }
    #[test]
    fn language_and_adaptive_ordering_are_validated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        for (raw, language) in [
            ("language = \"TR\"", "tr"),
            ("language = \"tr-TR\"", "tr"),
            ("language = \"tr_TR\"", "tr"),
            ("language = \"en-US\"", "en"),
        ] {
            fs::write(&path, raw).unwrap();
            assert_eq!(
                Config::load_from(&path, |s| panic!("{s}")).language,
                language
            );
        }
        let mut warnings = Vec::new();
        fs::write(
            &path,
            "language = \"de\"\nadaptive_ordering = \"yes\"\nnotifications = false",
        )
        .unwrap();
        let cfg = Config::load_from(&path, |s| warnings.push(s.to_owned()));
        assert_eq!(cfg.language, "en");
        assert!(cfg.adaptive_ordering);
        assert!(!cfg.notifications);
        assert_eq!(warnings.len(), 2);
        assert!(warnings.iter().any(|w| w.contains("invalid language")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("invalid adaptive_ordering")));
        fs::write(&path, "language = 7\nadaptive_ordering = false").unwrap();
        let mut warnings = Vec::new();
        let cfg = Config::load_from(&path, |s| warnings.push(s.to_owned()));
        assert_eq!(warnings.len(), 1);
        assert!(!cfg.adaptive_ordering);
    }
    #[test]
    fn formats_table_is_parsed_and_validated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "[formats]\nwebp = [\"ICO\", \"png\", \"jpeg\", \"png\", 5, \"webp\", \"xyz\"]\n\
             jpeg = []\nnope = [\"png\"]\nmp4 = \"mp3\"\n",
        )
        .unwrap();
        let mut warnings = Vec::new();
        let cfg = Config::load_from(&path, |s| warnings.push(s.to_owned()));
        assert_eq!(cfg.formats.len(), 2);
        assert_eq!(cfg.formats["webp"], ["ico", "png", "jpg"]);
        assert!(cfg.formats["jpg"].is_empty());
        // 5, "webp" (self), "xyz", unknown extension, non-array value.
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        fs::write(&path, "formats = 3").unwrap();
        let mut warnings = Vec::new();
        let cfg = Config::load_from(&path, |s| warnings.push(s.to_owned()));
        assert!(cfg.formats.is_empty());
        assert_eq!(warnings.len(), 1);
    }
    #[test]
    fn hidden_actions_are_validated_and_change_the_menu() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "hidden_actions = [\"strip\", \"fit-size\", \"strip\", \"later\", 5, \"profile\", \"combine-pdf\"]\n",
        )
        .unwrap();
        let mut warnings = Vec::new();
        let cfg = Config::load_from(&path, |s| warnings.push(s.to_owned()));
        let hidden = [
            Action::Strip,
            Action::FitSize,
            Action::Profile,
            Action::Combine,
        ];
        assert_eq!(cfg.hidden_actions, hidden);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(!cfg.same_menu(&Config::default()));
        cfg.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path, |s| panic!("{s}")), cfg);
        fs::write(&path, "hidden_actions = \"strip\"").unwrap();
        let mut warnings = Vec::new();
        let cfg = Config::load_from(&path, |s| warnings.push(s.to_owned()));
        assert_eq!((cfg, warnings.len()), (Config::default(), 1));
    }
    #[test]
    fn save_to_roundtrips_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/fliQ/config.toml");
        let mut cfg = Config {
            language: "tr".into(),
            theme: Theme::Light,
            adaptive_ordering: false,
            max_threads: 2,
            performance_mode: PerformanceMode::Eco,
            webp_lossless: true,
            ..Config::default()
        };
        cfg.formats
            .insert("webp".into(), vec!["jpg".into(), "png".into()]);
        cfg.formats.insert("mp4".into(), Vec::new());
        cfg.save_to(&path).unwrap();
        assert_eq!(Config::load_from(&path, |s| panic!("{s}")), cfg);
        // Overwriting replaces the file and leaves no temporary siblings.
        Config::default().save_to(&path).unwrap();
        assert_eq!(
            Config::load_from(&path, |s| panic!("{s}")),
            Config::default()
        );
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
}
