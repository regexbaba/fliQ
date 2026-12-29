use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "fliq",
    bin_name = "fliq",
    version,
    about = "Convert files with fliQ"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Apply web, email, social or a saved custom image profile.
    Profile {
        #[arg(long)]
        id: String,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Compress JPEG, PNG or WebP files, keeping savings of at least 3%.
    Compress {
        #[arg(required = true, num_args = 1..)]
        files: Vec<PathBuf>,
    },
    /// Fit static images inside a box or scale by percentage. With --exact,
    /// give them a size of your own.
    Resize {
        #[arg(long, value_name = "WIDTHxHEIGHT|PERCENT", conflicts_with = "exact")]
        size: Option<crate::convert::size::Resize>,
        /// Exactly this size, enlarged if needed. Leave a side out to keep the
        /// proportions: 1200x800, 1200x, x800 or 150%.
        #[arg(long, value_name = "SIZE")]
        exact: Option<crate::convert::exact::Exact>,
        /// For another shape: crop, stretch, transparent, a color as #rrggbb, or
        /// own-color for the general color of the picture.
        #[arg(long, requires = "exact")]
        shape: Option<crate::convert::exact::Shape>,
        /// Save as jpg, png or webp.
        #[arg(long, value_name = "FORMAT", requires = "exact", value_parser = crate::convert::exact::writable)]
        to: Option<crate::formats::Format>,
        /// Largest file size in decimal kilobytes.
        #[arg(long, value_name = "KB", requires = "exact", value_parser = clap::value_parser!(u32).range(1..=1_000_000))]
        limit: Option<u32>,
        #[arg(required = true, num_args = 1..)]
        files: Vec<PathBuf>,
    },
    /// Reduce static images to at most the specified decimal kilobytes.
    FitSize {
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=1_000_000))]
        kb: Option<u32>,
        #[arg(required = true, num_args = 1..)]
        files: Vec<PathBuf>,
    },
    /// Compress video.
    CompressVideo {
        #[arg(long, value_enum)]
        quality: Option<crate::config::VideoQuality>,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Fit video to size.
    FitVideo {
        #[arg(long,value_parser=clap::value_parser!(u32).range(1..=10_000_000))]
        kb: Option<u32>,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Merge PDFs.
    MergePdf {
        /// Explorer hands the files over in any order, so its worker sorts them
        /// by name without this. A console command always keeps the order.
        #[arg(long, hide = true)]
        keep_order: bool,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Split PDF.
    SplitPdf {
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Extract PDF pages.
    ExtractPages {
        #[arg(long, value_name = "1,3-5")]
        pages: Option<String>,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Make a PDF smaller without changing what its pages show.
    CompressPdf {
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Protect PDFs with a password. Asks for it when --password is missing.
    LockPdf {
        #[arg(long, value_name = "TEXT")]
        password: Option<crate::secret::Secret>,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Save copies of PDFs without the password that you know.
    UnlockPdf {
        #[arg(long, value_name = "TEXT")]
        password: Option<crate::secret::Secret>,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Save the text of pictures and PDFs as a text file.
    ExtractText {
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Turn pictures and videos into a known format such as 9:16.
    Aspect {
        #[arg(long, value_enum)]
        ratio: crate::convert::aspect::Ratio,
        /// What to do with a picture of another shape.
        #[arg(long, value_enum, default_value = "crop")]
        fill: crate::convert::aspect::Fill,
        /// Keep the resolution of pictures instead of the size to publish.
        #[arg(long)]
        full: bool,
        /// Largest file size in decimal kilobytes.
        #[arg(long, value_name = "KB", value_parser = clap::value_parser!(u32).range(1..=10_000_000))]
        limit: Option<u32>,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Open the window that asks for the options of one job.
    #[cfg(windows)]
    #[command(hide = true)]
    Custom {
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Open the same window at the size.
    #[cfg(windows)]
    #[command(hide = true)]
    ResizeWindow {
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Remove location and metadata without re-encoding image pixels.
    Strip {
        #[arg(required = true, num_args = 1..)]
        files: Vec<PathBuf>,
    },
    #[cfg(windows)]
    #[command(hide = true)]
    Reveal { uri: String },
    #[cfg(windows)]
    #[command(hide = true)]
    Retry { batch: String },
    #[cfg(windows)]
    #[command(hide = true)]
    ShellBatch,
    /// Combine images into one PDF, sorted by file name with numbers in order.
    CombinePdf {
        /// Use the files in the order they are given instead.
        #[arg(long)]
        keep_order: bool,
        #[arg(required=true,num_args=1..)]
        files: Vec<PathBuf>,
    },
    /// Extract a video sound track as MP3.
    ExtractAudio {
        #[arg(required = true, num_args = 1..)]
        files: Vec<PathBuf>,
    },
    /// Convert one or more files to a target format.
    Convert {
        #[arg(required = true, num_args = 1..)]
        files: Vec<PathBuf>,
        /// Target format, for example png, mp4, webm or mp3.
        #[arg(long, value_name = "FORMAT")]
        to: String,
        /// Fill transparent areas in JPEG pictures (ignored for other targets and PDF pages).
        #[arg(long, value_name = "#rrggbb", value_parser = background_color)]
        background: Option<[u8; 3]>,
    },
    /// Add fliQ to the Explorer context menu.
    Register,
    /// Remove fliQ from the Explorer context menu.
    Unregister,
}

fn background_color(text: &str) -> Result<[u8; 3], &'static str> {
    crate::convert::exact::parse_color(text).map_err(|_| "use #rrggbb, for example #ffffff")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_background_requires_a_hex_color() {
        let parse = |value| {
            Cli::try_parse_from([
                "fliq",
                "convert",
                "a.png",
                "--to",
                "jpg",
                "--background",
                value,
            ])
        };
        let Command::Convert { background, .. } = parse("#1234Ab").unwrap().command else {
            panic!("expected convert")
        };
        assert_eq!(background, Some([18, 52, 171]));
        for bad in ["123456", "#fff", "#gggggg", "crop"] {
            assert!(parse(bad).err().unwrap().to_string().contains("#rrggbb"));
        }
    }

    #[test]
    fn convert_requires_files_and_target() {
        assert!(Cli::try_parse_from(["fliq", "convert", "--to", "png"]).is_err());
        assert!(Cli::try_parse_from(["fliq", "convert", "a.jpg"]).is_err());
        let cli =
            Cli::try_parse_from(["fliq", "convert", "a.jpg", "b c.jpg", "--to", "png"]).unwrap();
        let Command::Convert { files, to, .. } = cli.command else {
            panic!("expected convert")
        };
        assert_eq!(files, [PathBuf::from("a.jpg"), PathBuf::from("b c.jpg")]);
        assert_eq!(to, "png");
    }
}
