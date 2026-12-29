mod animated;
pub(crate) mod animation;
pub mod aspect;
pub(crate) mod avif;
mod compress;
pub mod exact;
pub(crate) mod icc;
pub mod image;
pub(crate) mod jpeg_end;
pub(crate) mod scale;
pub mod size;
mod strip;
pub(crate) mod strips;
pub(crate) mod tiff;
mod webp;

use self::image::ImageOptions;
use crate::{config::Config, error::Result, formats::Format, i18n::Translator};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Profile,
    #[serde(rename = "compress-video")]
    CompressVideo,
    #[serde(rename = "fit-video")]
    FitVideo,
    #[serde(rename = "merge-pdf")]
    MergePdf,
    #[serde(rename = "split-pdf")]
    SplitPdf,
    #[serde(rename = "extract-pages")]
    ExtractPages,
    #[serde(rename = "compress-pdf")]
    CompressPdf,
    #[serde(rename = "lock-pdf")]
    LockPdf,
    #[serde(rename = "unlock-pdf")]
    UnlockPdf,
    #[serde(rename = "extract-text")]
    ExtractText,
    /// Opens the window that asks for the options of one job.
    Custom,
    /// The same window, opened at the size.
    #[serde(rename = "resize-window")]
    ResizeWindow,
    /// A known picture format such as 9:16, ready to publish.
    Aspect,

    Compress,
    Resize,
    #[serde(rename = "fit-size")]
    FitSize,
    Strip,
    // The command names work in config.toml as well.
    #[serde(alias = "extract-audio")]
    Extract,
    #[serde(alias = "combine-pdf")]
    Combine,
}

impl Action {
    /// The CLI subcommand that runs this action.
    pub fn verb(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Combine => "combine-pdf",
            Self::Extract => "extract-audio",
            Self::CompressVideo => "compress-video",
            Self::FitVideo => "fit-video",
            Self::MergePdf => "merge-pdf",
            Self::SplitPdf => "split-pdf",
            Self::ExtractPages => "extract-pages",
            Self::CompressPdf => "compress-pdf",
            Self::LockPdf => "lock-pdf",
            Self::UnlockPdf => "unlock-pdf",
            Self::ExtractText => "extract-text",
            Self::Custom => "custom",
            Self::ResizeWindow => "resize-window",
            Self::Aspect => "aspect",
            Self::Compress => "compress",
            Self::Resize => "resize",
            Self::FitSize => "fit-size",
            Self::Strip => "strip",
        }
    }
}

#[derive(Debug)]
pub(crate) struct RunOutput {
    pub(crate) output: PathBuf,
    pub(crate) remux: bool,
    pub(crate) source: Option<Format>,
    /// Animated inputs that kept only their first frame.
    pub(crate) stills: usize,
    /// Inputs that ended early, so part of the picture may be missing.
    pub(crate) partial: usize,
    /// Bytes of the input and of the file made from it.
    pub(crate) sizes: Option<(u64, u64)>,
}

impl From<PathBuf> for RunOutput {
    fn from(output: PathBuf) -> Self {
        Self {
            output,
            remux: false,
            source: None,
            stills: 0,
            partial: 0,
            sizes: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Operation {
    Convert(Format),
    Action(Action),
}

fn convert_detected(
    path: &Path,
    source: Format,
    to: Format,
    opts: &ImageOptions,
    windowed: bool,
) -> Result<RunOutput> {
    let (output, still) = if !source.is_picture()
        || matches!(source, Format::Svg | Format::Heic | Format::Avif)
        || to == Format::Pdf
    {
        let output = crate::documents::convert(path, source, to, opts, windowed)?;
        let still = output != path && animation::is_animated(path, source);
        (output, still)
    } else {
        image::convert_detected(path, source, to, opts)?
    };
    Ok(RunOutput {
        output,
        remux: false,
        source: Some(source),
        stills: usize::from(still),
        partial: 0,
        sizes: None,
    })
}

impl Operation {
    /// All selected files together make one result.
    #[cfg(windows)]
    pub(crate) fn groups(self) -> bool {
        matches!(self, Self::Action(Action::Combine | Action::MergePdf))
    }

    /// The `(source, target)` pair to count for adaptive menu ordering, if
    /// this was a real conversion of `input` into a new file using the actual
    /// detected source format.
    pub(crate) fn usage_pair(
        self,
        input: &Path,
        result: &RunOutput,
        config: &Config,
    ) -> Option<(Format, Format)> {
        let Self::Convert(target) = self else {
            return None;
        };
        if !config.adaptive_ordering || result.output == input {
            return None;
        }
        let source = result.source?;
        (source != target).then_some((source, target))
    }

    pub(crate) fn options(self, config: &Config) -> ImageOptions {
        ImageOptions {
            profile: config.active_profile.clone(),
            jpeg_background: exact::parse_color(&config.jpeg_background).unwrap_or([255; 3]),
            jpeg_quality: if self == Self::Action(Action::Compress) {
                config.compress_jpeg_quality
            } else {
                config.jpeg_quality
            },
            resize: config.resize.parse().unwrap_or_default(),
            performance_mode: config.performance_mode,
            max_threads: config.max_threads,
            video_quality: config.video_quality,
            video_target_kb: config.video_target_kb,
            pdf_pages: config.pdf_pages.clone(),
            target_kb: config.target_kb,
            webp_quality: config.webp_quality,
            webp_lossless: config.webp_lossless,
            ..Default::default()
        }
    }

    pub(crate) fn run(
        self,
        path: &Path,
        opts: &ImageOptions,
        notifications: Option<bool>,
    ) -> Result<RunOutput> {
        let mut outcome = self
            .perform(path, opts, notifications)
            .map_err(|error| error.for_file(path))?;
        if outcome.output != path {
            outcome.partial = usize::from(jpeg_end::is_cut_short(path));
            let size = |path: &Path| path.metadata().ok().filter(|m| m.is_file());
            outcome.sizes = size(path)
                .zip(size(&outcome.output))
                .map(|(before, after)| (before.len(), after.len()));
        }
        Ok(outcome)
    }

    fn perform(
        self,
        path: &Path,
        opts: &ImageOptions,
        notifications: Option<bool>,
    ) -> Result<RunOutput> {
        use crate::resources::Reservation;
        // Decoded copies: the picture with a rotated or converted second one
        // and encoder buffers. Resampling also keeps floating point rows.
        let _reservation = match self {
            // Lossless WebP keeps several working copies.
            Self::Convert(Format::Webp) => Reservation::image(path, 6),
            Self::Convert(Format::Jpeg | Format::Png | Format::Bmp | Format::Tiff)
            | Self::Action(Action::Compress) => Reservation::image(path, 3),
            Self::Action(Action::Resize) if opts.sizing.is_some_and(|s| s.may_be_large()) => {
                Reservation::exclusive()
            }
            Self::Action(Action::Profile | Action::Resize | Action::FitSize | Action::Aspect) => {
                Reservation::image(path, 8)
            }
            Self::Action(Action::Strip) => Reservation::image(path, 0),
            _ => Reservation::exclusive(),
        }?;
        #[cfg(windows)]
        if let Self::Convert(_) | Self::Action(Action::Extract) = self {
            let source = crate::formats::detect(path)?;
            if source.is_video() || source.is_audio() {
                let to = match self {
                    Self::Convert(to) if to == source => {
                        return Ok(RunOutput {
                            output: path.to_owned(),
                            remux: false,
                            source: Some(source),
                            stills: 0,
                            partial: 0,
                            sizes: None,
                        });
                    }
                    Self::Convert(to)
                        if to.is_audio()
                            || (source.is_video() && (to.is_video() || to == Format::Gif)) =>
                    {
                        to
                    }
                    Self::Action(Action::Extract) if source.is_video() => Format::Mp3,
                    _ => return Err(crate::error::FliqError::UnsupportedFormat),
                };
                return crate::ffmpeg::convert(path, to, notifications, opts).map(
                    |(output, remux)| RunOutput {
                        output,
                        remux,
                        source: Some(source),
                        stills: 0,
                        partial: 0,
                        sizes: None,
                    },
                );
            }
            if let Self::Convert(to) = self {
                return convert_detected(path, source, to, opts, notifications.is_some());
            }
        }
        // Without Media Foundation helpers, documents and vector pictures still
        // go through the same converters as on Windows.
        #[cfg(not(windows))]
        if let Self::Convert(to) = self {
            let source = crate::formats::detect(path)?;
            return convert_detected(path, source, to, opts, notifications.is_some());
        }
        match self {
            Self::Action(Action::CompressVideo | Action::FitVideo) => {
                #[cfg(windows)]
                {
                    if !crate::formats::detect(path)?.is_video() {
                        return Err(crate::error::FliqError::UnsupportedFormat);
                    }
                    let target =
                        (self == Self::Action(Action::FitVideo)).then_some(opts.video_target_kb);
                    crate::ffmpeg::compress::compress(path, opts, target, None, notifications)
                }
                #[cfg(not(windows))]
                {
                    Err(crate::error::FliqError::WindowsOnly)
                }
            }
            Self::Action(Action::SplitPdf) => {
                crate::documents::edit::split(path, notifications.is_some())
            }
            Self::Action(Action::ExtractPages) => {
                crate::documents::edit::extract(path, &opts.pdf_pages, notifications.is_some())
            }
            Self::Action(Action::Aspect) => {
                let aspect = opts.aspect.unwrap_or_default();
                #[cfg(windows)]
                if crate::formats::detect(path)?.is_video() {
                    return crate::ffmpeg::compress::compress(
                        path,
                        opts,
                        opts.limit_kb,
                        Some(aspect),
                        notifications,
                    )
                    .map(RunOutput::from);
                }
                aspect::transform(path, aspect, opts)
            }
            Self::Action(Action::CompressPdf) => {
                crate::documents::shrink::shrink(path, notifications.is_some())
            }
            Self::Action(Action::LockPdf) => {
                crate::documents::password::lock(path, opts.password.as_ref())
            }
            Self::Action(Action::UnlockPdf) => {
                crate::documents::password::unlock(path, opts.password.as_ref())
            }
            Self::Action(Action::ExtractText) => {
                crate::documents::text::extract(path, notifications.is_some())
            }
            Self::Convert(_)
            | Self::Action(
                Action::Extract
                | Action::Combine
                | Action::MergePdf
                | Action::Custom
                | Action::ResizeWindow,
            ) => Err(crate::error::FliqError::UnsupportedFormat),
            Self::Action(Action::Profile) => size::profile(path, opts),
            Self::Action(Action::Compress) => compress::compress(path, opts),
            Self::Action(Action::Resize) if opts.sizing.is_some() => {
                exact::transform(path, &opts.sizing.expect("checked above"), opts)
            }
            Self::Action(Action::Resize | Action::FitSize) => {
                size::transform(path, opts, self == Self::Action(Action::FitSize))
            }
            Self::Action(Action::Strip) => strip::strip(path),
        }
        .map(RunOutput::from)
    }

    pub(crate) fn skip_reason(self, text: &Translator) -> String {
        text.text(match self {
            Self::Convert(to) => {
                return text.fill("skip-format", &[("format", to.display_name().into())])
            }
            Self::Action(Action::Compress) => "skip-optimised",
            Self::Action(Action::Profile | Action::Resize | Action::Aspect) => "skip-dimensions",
            Self::Action(Action::FitSize) => "skip-size",
            Self::Action(Action::Strip) => "skip-clean",
            Self::Action(Action::CompressVideo | Action::CompressPdf) => "skip-reduction",
            Self::Action(Action::FitVideo) => "skip-video",
            Self::Action(Action::SplitPdf | Action::ExtractPages) => "skip-pages",
            Self::Action(Action::Combine | Action::MergePdf) => "skip-combined",
            Self::Action(Action::Extract) => "skip-audio",
            Self::Action(Action::UnlockPdf) => "skip-unlocked",
            Self::Action(
                Action::LockPdf | Action::ExtractText | Action::Custom | Action::ResizeWindow,
            ) => "skip-clean",
        })
    }
}
