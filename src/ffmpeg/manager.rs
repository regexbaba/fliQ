use super::hidden;
use crate::error::{FliqError, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, IsTerminal, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock, PoisonError},
};

#[derive(Deserialize)]
struct Spec {
    url: String,
    sha256: String,
    files: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Map {
    ffmpeg: Spec,
    pdfium: Spec,
}

pub(super) struct Pack {
    bin: PathBuf,
    // Hold verified files open without write/delete sharing through child exit.
    _guards: Vec<File>,
}

impl Pack {
    pub(super) fn command(&self, tool: &str) -> Command {
        let mut cmd = hidden(&self.bin.join(tool));
        cmd.current_dir(&self.bin).env_remove("FFREPORT");
        cmd
    }
}

fn checked(path: &Path, expected: &str) -> Result<File> {
    let mut file = File::options().read(true).share_mode(1).open(path)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    if format!("{:x}", hash.finalize()) != expected {
        return Err(FliqError::Media(format!(
            "SHA-256 mismatch for {}",
            path.display()
        )));
    }
    Ok(file)
}

fn verify(bin: &Path, spec: &Spec) -> Result<Pack> {
    let mut guards = vec![];
    for entry in fs::read_dir(bin)? {
        let entry = entry?;
        let name = entry.file_name();
        let expected = spec
            .files
            .get(name.to_string_lossy().as_ref())
            .filter(|_| entry.file_type().is_ok_and(|ty| ty.is_file()))
            .ok_or_else(|| FliqError::Media("Unexpected component file".into()))?;
        guards.push(checked(&entry.path(), expected)?);
    }
    if guards.len() != spec.files.len() {
        return Err(FliqError::Media("Incomplete component".into()));
    }
    Ok(Pack {
        bin: bin.to_owned(),
        _guards: guards,
    })
}

fn consent(windowed: bool, label: &str) -> Result<bool> {
    if windowed {
        return crate::notify::download_consent(label);
    }
    if !io::stdin().is_terminal() {
        return Err(FliqError::Media(
            "Run this command in an interactive console to approve the component download".into(),
        ));
    }
    eprint!("{label}. Download? [y/N] ");
    io::stderr().flush()?;
    let mut reply = String::new();
    io::stdin().read_line(&mut reply)?;
    Ok(matches!(
        reply.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn install(root: &Path, spec: &Spec, windowed: bool, label: &str) -> Result<Pack> {
    fs::create_dir_all(root)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("install.lock"))?;
    lock.lock()?;
    let dest = root.join(&spec.sha256);
    if dest.try_exists()? {
        return verify(&dest, spec);
    }
    if !consent(windowed, label)? {
        return Err(FliqError::Cancelled);
    }
    let temp = tempfile::tempdir_in(root)?;
    let archive = temp.path().join("pack.zip");
    let system =
        PathBuf::from(env::var_os("SystemRoot").ok_or(FliqError::WindowsOnly)?).join("System32");
    let status = hidden(&system.join("curl.exe"))
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--max-time",
            "600",
            "--output",
        ])
        .arg(&archive)
        .arg(&spec.url)
        .status()?;
    if !status.success() {
        return Err(FliqError::Media(format!(
            "Component download failed ({status})"
        )));
    }
    let _archive_guard = checked(&archive, &spec.sha256)?;
    let status = hidden(&system.join("tar.exe"))
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(temp.path())
        .status()?;
    if !status.success() {
        return Err(FliqError::Media("Component extraction failed".into()));
    }
    let bin = if spec.url.ends_with(".tgz") {
        temp.path().join("bin")
    } else {
        let folder = spec
            .url
            .rsplit('/')
            .next()
            .and_then(|n| n.strip_suffix(".zip"))
            .ok_or_else(|| FliqError::InvalidMap("invalid component URL".into()))?;
        temp.path().join(folder).join("bin")
    };
    // Publish only the allowlisted tools and runtime libraries.
    let staging = temp.path().join("verified");
    fs::create_dir(&staging)?;
    for name in spec.files.keys() {
        fs::rename(bin.join(name), staging.join(name))?;
    }
    drop(verify(&staging, spec)?);
    fs::rename(staging, &dest)?;
    verify(&dest, spec)
}

pub(super) fn get(windowed: bool) -> Result<&'static Pack> {
    static PACK: OnceLock<Result<Pack>> = OnceLock::new();
    match PACK.get_or_init(|| {
        let root = PathBuf::from(
            env::var_os("LOCALAPPDATA")
                .ok_or_else(|| FliqError::Media("Missing LOCALAPPDATA".into()))?,
        )
        .join("fliQ/ffmpeg");
        let map: Map = serde_json::from_str(include_str!("../../assets/formats.json"))?;
        install(&root, &map.ffmpeg, windowed, "Video pack needed (~80 MB)")
    }) {
        Ok(pack) => Ok(pack),
        Err(FliqError::Cancelled) => Err(FliqError::Cancelled),
        Err(err) => Err(FliqError::Media(err.to_string())),
    }
}

// Keep the verified DLL open without write or delete sharing for the lifetime
// of pdfium-render's process-wide dynamic bindings.
pub(crate) fn pdfium_path(windowed: bool) -> Result<PathBuf> {
    static PDF: Mutex<Option<Pack>> = Mutex::new(None);
    let mut cached = PDF.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(pack) = cached.as_ref() {
        return Ok(pack.bin.join("pdfium.dll"));
    }
    let root = PathBuf::from(
        env::var_os("LOCALAPPDATA")
            .ok_or_else(|| FliqError::Document("Missing LOCALAPPDATA".into()))?,
    )
    .join("fliQ/pdfium");
    let map: Map = serde_json::from_str(include_str!("../../assets/formats.json"))?;
    match install(&root, &map.pdfium, windowed, "PDF renderer needed (~4 MB)") {
        Ok(pack) => {
            let path = pack.bin.join("pdfium.dll");
            *cached = Some(pack);
            Ok(path)
        }
        Err(FliqError::Cancelled) => Err(FliqError::Cancelled),
        Err(err) => Err(FliqError::Document(err.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_and_cache_integrity() {
        let map = serde_json::from_str::<Map>(include_str!("../../assets/formats.json")).unwrap();
        let spec = map.ffmpeg;
        assert!(spec.url.starts_with("https://") && spec.url.contains("win64-lgpl"));
        assert_eq!(spec.sha256.len(), 64);
        for name in ["ffmpeg.exe", "ffprobe.exe"] {
            assert_eq!(spec.files[name].len(), 64);
        }
        let dir = tempfile::tempdir().unwrap();
        assert!(verify(dir.path(), &spec).is_err());
        fs::write(dir.path().join("ffprobe.exe"), b"tampered").unwrap();
        assert!(verify(dir.path(), &spec)
            .err()
            .unwrap()
            .to_string()
            .contains("SHA-256"));

        let pdfium = map.pdfium;
        assert!(pdfium.url.starts_with("https://") && pdfium.url.ends_with(".tgz"));
        assert_eq!(pdfium.sha256.len(), 64);
        assert_eq!(pdfium.files["pdfium.dll"].len(), 64);
        let pdf_dir = tempfile::tempdir().unwrap();
        assert!(verify(pdf_dir.path(), &pdfium).is_err());
        fs::write(pdf_dir.path().join("pdfium.dll"), b"tampered").unwrap();
        assert!(verify(pdf_dir.path(), &pdfium)
            .err()
            .unwrap()
            .to_string()
            .contains("SHA-256"));
    }
}
