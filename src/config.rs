use crate::{convert::image::ImageOptions, log};
use directories::BaseDirs;
use serde::Serialize;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct Config {
    pub jpeg_quality: u8,
    pub webp_quality: u8,
    pub webp_lossless: bool,
    pub compress_jpeg_quality: u8,
    pub max_threads: usize,
    pub notifications: bool,
}

impl Default for Config {
    fn default() -> Self {
        let image = ImageOptions::default();
        Self {
            jpeg_quality: image.jpeg_quality,
            webp_quality: image.webp_quality,
            webp_lossless: image.webp_lossless,
            compress_jpeg_quality: 82,
            max_threads: 0,
            notifications: true,
        }
    }
}

impl Config {
    pub(crate) fn load() -> Self {
        let base = std::env::var_os("APPDATA")
            .filter(|p| !p.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| BaseDirs::new().map(|d| d.config_dir().to_owned()));
        let Some(base) = base else {
            log::report("warning: roaming configuration directory unavailable, using defaults");
            return Self::default();
        };
        Self::load_from(&base.join("fliQ/config.toml"), log::report)
    }

    fn load_from(dir_path: &Path, mut warn: impl FnMut(&str)) -> Self {
        let mut config = Self::default();
        let data = match read_or_create(dir_path) {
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
                        Ok(v) if ($valid)(v) => config.$key = v,
                        _ => warn(concat!(
                            "warning: invalid ",
                            stringify!($key),
                            " in config.toml, using default"
                        )),
                    }
                }
            };
        }
        let quality = |q: u8| (1..=100).contains(&q);
        read!(jpeg_quality, u8, quality);
        read!(webp_quality, u8, |q: u8| q <= 100);
        read!(compress_jpeg_quality, u8, quality);
        read!(webp_lossless, bool, |_| true);
        read!(max_threads, usize, |_| true);
        read!(notifications, bool, |_| true);
        config
    }

    pub(crate) fn threads(self, available: usize) -> usize {
        if self.max_threads == 0 {
            available
        } else {
            self.max_threads.min(available)
        }
    }
}

fn read_or_create(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        other => return other,
    }
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let defaults = toml::to_string(&Config::default()).map_err(io::Error::other)?;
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
    fn missing_creates_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fliQ/config.toml");
        assert_eq!(
            Config::load_from(&path, |s| panic!("{s}")),
            Config::default()
        );
        let data = fs::read_to_string(path).unwrap();
        assert!(data.contains("compress_jpeg_quality = 82"));
        assert_eq!(data.lines().count(), 6);
        assert_eq!(Config::default().threads(4), 4);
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
    }
    #[test]
    fn bad_values_preserve_valid_keys_and_original_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let raw="jpeg_quality=101\nwebp_quality=67\nnotifications=5\nmax_threads=-1\ncompress_jpeg_quality=0";
        fs::write(&path, raw).unwrap();
        let mut warnings = Vec::new();
        let cfg = Config::load_from(&path, |s| warnings.push(s.to_owned()));
        assert_eq!(warnings.len(), 4);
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
        assert_eq!(warnings.len(), 5);
    }
}
