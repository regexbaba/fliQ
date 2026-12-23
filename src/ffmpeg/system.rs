//! Tools that are already on the computer, so that fliQ need not download them.
use super::{
    hidden,
    manager::{checked, Pack},
    run_probe,
};
use crate::documents::external::places;
use std::{
    fs::{self, File},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

const OLDEST: u32 = 7;
/// What the menu offers. A build without one of these would fail later.
const NEEDED: [&str; 7] = [
    "aac",
    "flac",
    "gif",
    "libmp3lame",
    "libopus",
    "libvorbis",
    "libvpx-vp9",
];

/// Releases are named 8.1 or n8.1, daily builds N-12345 or by their date.
fn recent(version: &str) -> bool {
    let Some(name) = version
        .strip_prefix("ffmpeg version ")
        .and_then(|rest| rest.split_whitespace().next())
    else {
        return false;
    };
    if name.starts_with("N-") {
        return true;
    }
    let name = name.trim_start_matches('n');
    let end = name
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(name.len());
    match name[..end].parse::<u32>() {
        Ok(year @ 2000..) => year >= 2025,
        Ok(major) => major >= OLDEST,
        Err(_) => false,
    }
}

fn complete(listing: &str) -> bool {
    let has = |name: &str| {
        listing
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some(name))
    };
    NEEDED.iter().all(|name| has(name)) && (has("libx264") || has("libopenh264"))
}

/// Package managers put a small launcher or a link on PATH. Stopping a launcher
/// would leave the real program running, so find that program instead.
fn program(path: &Path) -> Option<PathBuf> {
    let mut path = path.to_owned();
    if let Ok(text) = fs::read_to_string(path.with_extension("shim")) {
        let line = text.lines().find_map(|l| l.trim().strip_prefix("path"))?;
        path = line
            .trim_start()
            .strip_prefix('=')?
            .trim()
            .trim_matches('"')
            .into();
    }
    let dir = path.parent()?;
    if dir.ends_with(r"chocolatey\bin") {
        path = dir
            .parent()?
            .join(r"lib\ffmpeg\tools\ffmpeg\bin")
            .join(path.file_name()?);
    }
    let real = path.canonicalize().ok()?;
    // FFmpeg gets this folder as its working directory. Network copies are out.
    let real = PathBuf::from(real.to_str()?.strip_prefix(r"\\?\")?);
    (real.is_absolute() && real.is_file()).then_some(real)
}

fn guard(path: &Path) -> Option<File> {
    File::options().read(true).share_mode(1).open(path).ok()
}

/// The encoder list of a recent, complete build. Starting a large FFmpeg takes
/// a while, and one start prints the version as well.
fn listing(ffmpeg: &Path) -> Option<String> {
    let mut cmd = hidden(ffmpeg);
    cmd.current_dir(ffmpeg.parent()?)
        .env_remove("FFREPORT")
        .arg("-encoders");
    let out = run_probe(&mut cmd, Duration::from_secs(10)).ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.success() && recent(&String::from_utf8_lossy(&out.stderr)) && complete(&text))
        .then_some(text)
}

fn usable(ffmpeg: &Path) -> Option<Pack> {
    let bin = ffmpeg.parent()?;
    // Keep both programs unchanged while fliQ uses them.
    let guards = vec![guard(ffmpeg)?, guard(&bin.join("ffprobe.exe"))?];
    Some(Pack {
        bin: bin.to_owned(),
        encoders: Some(listing(ffmpeg)?),
        _guards: guards,
    })
}

pub(super) fn ffmpeg() -> Option<Pack> {
    let mut found: Vec<_> = places("ffmpeg.exe", r"ffmpeg\bin")
        .filter_map(|path| program(&path))
        .collect();
    found.dedup();
    found.iter().find_map(|path| usable(path))
}

/// PDFium runs inside fliQ, and another build can crash it. Only the exact
/// library that fliQ would download is accepted.
pub(super) fn pdfium(sha256: &str) -> Option<Pack> {
    places("pdfium.dll", r"pdfium\bin").find_map(|path| {
        Some(Pack {
            bin: path.parent()?.to_owned(),
            encoders: None,
            _guards: vec![checked(&path, sha256).ok()?],
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_recent_builds_count() {
        for good in [
            "7.1-full_build-www.gyan.dev Copyright",
            "n8.1.3-1018-g945159fc5b Copyright",
            "N-118000-gabcdef Copyright",
            "2026-11-30-git-abc-essentials_build Copyright",
            "8",
        ] {
            assert!(recent(&format!("ffmpeg version {good}")), "{good}");
        }
        for old in ["6.1.1", "n4.4", "2020-01-01-git", "git", ""] {
            assert!(!recent(&format!("ffmpeg version {old}")), "{old}");
        }
        assert!(!recent("7.1"));
    }

    #[test]
    fn builds_without_a_needed_encoder_are_skipped() {
        let mut listing: String = NEEDED
            .iter()
            .map(|n| format!(" A....D {n}  text\n"))
            .collect();
        assert!(!complete(&listing));
        listing.push_str(" V....D libx264  H.264\n");
        assert!(complete(&listing));
        assert!(!complete(&listing.replace("libopus", "opus")));
    }

    #[test]
    fn launchers_lead_to_the_real_program() {
        let tmp = tempfile::tempdir().unwrap();
        let root = PathBuf::from(
            tmp.path()
                .canonicalize()
                .unwrap()
                .to_str()
                .unwrap()
                .replace(r"\\?\", ""),
        );
        let make = |name: &str| {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"x").unwrap();
            path
        };
        let real = make(r"apps\çalışan\bin\ffmpeg.exe");
        assert_eq!(program(&real), Some(real.clone()));
        let scoop = make(r"shims\ffmpeg.exe");
        let shim = format!("path = \"{}\"\r\nargs = \r\n", real.display());
        fs::write(scoop.with_extension("shim"), shim).unwrap();
        assert_eq!(program(&scoop), Some(real));
        let choco = make(r"chocolatey\bin\ffmpeg.exe");
        assert_eq!(program(&choco), None);
        let real = make(r"chocolatey\lib\ffmpeg\tools\ffmpeg\bin\ffmpeg.exe");
        assert_eq!(program(&choco), Some(real.clone()));
        // Not a program, and no ffprobe beside it.
        assert!(usable(&real).is_none());
    }

    #[test]
    fn another_pdfium_build_is_not_loaded() {
        assert!(pdfium(&"0".repeat(64)).is_none());
    }
}
