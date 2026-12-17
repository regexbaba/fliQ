mod compress;
pub mod image;
mod strip;

use self::image::ImageOptions;
use crate::{config::Config, error::Result, formats::Format};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Action {
    Compress,
    Strip,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Operation {
    Convert(Format),
    Action(Action),
}

impl Operation {
    pub(crate) fn options(self, config: Config) -> ImageOptions {
        ImageOptions {
            jpeg_quality: if self == Self::Action(Action::Compress) {
                config.compress_jpeg_quality
            } else {
                config.jpeg_quality
            },
            webp_quality: config.webp_quality,
            webp_lossless: config.webp_lossless,
        }
    }

    pub(crate) fn run(self, path: &Path, opts: &ImageOptions) -> Result<PathBuf> {
        match self {
            Self::Convert(to) => image::convert(path, to, opts),
            Self::Action(Action::Compress) => compress::compress(path, opts),
            Self::Action(Action::Strip) => strip::strip(path),
        }
    }

    pub(crate) fn skip_reason(self) -> String {
        match self {
            Self::Convert(to) => format!("already {}", to.display_name()),
            Self::Action(Action::Compress) => "already optimised".into(),
            Self::Action(Action::Strip) => "already clean".into(),
        }
    }
}
