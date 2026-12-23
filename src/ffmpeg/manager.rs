use super::hidden;
use crate::{
    error::{Code, FliqError, Result},
    i18n::Translator,
};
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
        return Err(FliqError::media(
            Code::ComponentInvalid,
            format!("SHA-256 mismatch for {}", path.display()),
        ));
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
            .ok_or_else(|| FliqError::media(Code::ComponentInvalid, "Unexpected component file"))?;
        guards.push(checked(&entry.path(), expected)?);
    }
    if guards.len() != spec.files.len() {
        return Err(FliqError::media(
            Code::ComponentInvalid,
            "Incomplete component",
        ));
    }
    Ok(Pack {
        bin: bin.to_owned(),
        _guards: guards,
    })
}

fn consent(windowed: bool, id: &str) -> Result<bool> {
    let text = Translator::current();
    let label = text.text(&format!("tool-{id}"));
    if windowed {
        return crate::notify::download_consent(&label, &text);
    }
    if !io::stdin().is_terminal() {
        return Err(FliqError::media(
            Code::ConsentNeeded,
            "Run this command in an interactive console to approve the component download",
        ));
    }
    eprint!("{label}. {} ", text.text("cli-download"));
    io::stderr().flush()?;
    let mut reply = String::new();
    io::stdin().read_line(&mut reply)?;
    Ok(matches!(
        reply.trim().to_ascii_lowercase().as_str(),
        "y" | "yes" | "e" | "evet"
    ))
}

fn install(root: &Path, spec: &Spec, windowed: bool, id: &str) -> Result<Pack> {
    install_with(root, spec, |system, archive| {
        if !consent(windowed, id)? {
            return Err(FliqError::Cancelled);
        }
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
            .arg(archive)
            .arg(&spec.url)
            .status()
            .map_err(|e| FliqError::Start("curl", e))?;
        if !status.success() {
            return Err(FliqError::media(
                Code::DownloadFailed,
                format!("Component download failed ({status})"),
            ));
        }
        Ok(())
    })
}

// Keep the lock, integrity checks and publication identical for every download.
fn install_with(
    root: &Path,
    spec: &Spec,
    download: impl FnOnce(&Path, &Path) -> Result<()>,
) -> Result<Pack> {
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
    let temp = tempfile::tempdir_in(root)?;
    let archive = temp.path().join("pack.zip");
    let system =
        PathBuf::from(env::var_os("SystemRoot").ok_or(FliqError::WindowsOnly)?).join("System32");
    download(&system, &archive)?;
    let _archive_guard = checked(&archive, &spec.sha256)?;
    let status = hidden(&system.join("tar.exe"))
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(temp.path())
        .status()
        .map_err(|e| FliqError::Start("tar", e))?;
    if !status.success() {
        return Err(FliqError::media(
            Code::ExtractFailed,
            "Component extraction failed",
        ));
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

#[derive(serde::Serialize)]
pub struct DependencyStatus {
    id: &'static str,
    path: PathBuf,
    status: &'static str,
}

struct Component {
    id: &'static str,
    spec: Spec,
}

fn components() -> Result<[Component; 2]> {
    let map: Map = serde_json::from_str(include_str!("../../assets/formats.json"))?;
    Ok([
        Component {
            id: "ffmpeg",
            spec: map.ffmpeg,
        },
        Component {
            id: "pdfium",
            spec: map.pdfium,
        },
    ])
}

fn local_root() -> Result<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("fliQ"))
        .ok_or_else(|| FliqError::media(Code::Internal, "Missing LOCALAPPDATA"))
}

impl Component {
    fn inspect(&self, base: &Path) -> DependencyStatus {
        let path = base.join(self.id).join(&self.spec.sha256);
        let status = match path.try_exists() {
            Ok(false) => "missing",
            Ok(true) if verify(&path, &self.spec).is_ok() => "ready",
            _ => "invalid",
        };
        DependencyStatus {
            id: self.id,
            path,
            status,
        }
    }
}

/// Check installed files without prompting, downloading or creating folders.
pub fn dependency_status() -> Result<[DependencyStatus; 2]> {
    let base = local_root()?;
    Ok(components()?.map(|component| component.inspect(&base)))
}

fn load_component(id: &str, windowed: bool) -> Result<Pack> {
    let component = components()?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| FliqError::InvalidMap("Unknown dependency".into()))?;
    install(
        &local_root()?.join(component.id),
        &component.spec,
        windowed,
        component.id,
    )
}

/// Settings must allow a retry after a declined or failed download.
pub fn install_dependency(id: &str) -> Result<()> {
    load_component(id, true).map(drop)
}

pub(super) fn get(windowed: bool) -> Result<&'static Pack> {
    static PACK: OnceLock<Result<Pack>> = OnceLock::new();
    match PACK.get_or_init(|| load_component("ffmpeg", windowed)) {
        Ok(pack) => Ok(pack),
        Err(FliqError::Cancelled) => Err(FliqError::Cancelled),
        Err(err) => Err(FliqError::media(err.code(), err.to_string())),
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
    match load_component("pdfium", windowed) {
        Ok(pack) => {
            let path = pack.bin.join("pdfium.dll");
            *cached = Some(pack);
            Ok(path)
        }
        Err(FliqError::Cancelled) => Err(FliqError::Cancelled),
        Err(err) => Err(FliqError::document(err.code(), err.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_checks_are_read_only_and_reject_unlisted_tools() {
        let temp = tempfile::tempdir().unwrap();
        let [mut tool, pdf] = components().unwrap();
        assert_eq!(pdf.id, "pdfium");
        assert_eq!(tool.id, "ffmpeg");
        tool.spec.files =
            BTreeMap::from([("tool.exe".into(), format!("{:x}", Sha256::digest(b"ok")))]);
        let missing = tool.inspect(temp.path());
        assert_eq!(missing.status, "missing");
        assert!(!temp.path().join(tool.id).exists());
        fs::create_dir_all(&missing.path).unwrap();
        let file = missing.path.join("tool.exe");
        fs::write(&file, b"ok").unwrap();
        assert_eq!(tool.inspect(temp.path()).status, "ready");
        fs::write(&file, b"tampered").unwrap();
        assert_eq!(tool.inspect(temp.path()).status, "invalid");
        assert!(install(&temp.path().join(tool.id), &tool.spec, false, "").is_err());
        assert_eq!(fs::read(file).unwrap(), b"tampered");
        assert!(matches!(
            install_dependency("../ffmpeg"),
            Err(FliqError::InvalidMap(_))
        ));
    }

    #[test]
    fn offline_install_retries_and_publishes_only_verified_files() {
        for mut tool in components().unwrap() {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join(tool.id);
            let (archive_name, folder, filename) = match tool.id {
                "ffmpeg" => ("sample.zip", "sample", "ffmpeg.exe"),
                "pdfium" => ("sample.tgz", "bin", "pdfium.dll"),
                _ => unreachable!(),
            };
            let bin = temp.path().join(folder);
            let bin = if folder == "bin" {
                bin
            } else {
                bin.join("bin")
            };
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join(filename), b"fixture").unwrap();
            fs::write(bin.join("extra.txt"), b"not shipped").unwrap();
            let archive = temp.path().join(archive_name);
            let tar = PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32/tar.exe");
            assert!(hidden(&tar)
                .current_dir(temp.path())
                .args(["-acf", archive_name, folder])
                .status()
                .unwrap()
                .success());
            tool.spec.url = format!("https://example.invalid/{archive_name}");
            tool.spec.sha256 = format!("{:x}", Sha256::digest(fs::read(&archive).unwrap()));
            tool.spec.files =
                BTreeMap::from([(filename.into(), format!("{:x}", Sha256::digest(b"fixture")))]);
            let dest = root.join(&tool.spec.sha256);

            assert!(matches!(
                install_with(&root, &tool.spec, |_, _| Err(FliqError::Cancelled)),
                Err(FliqError::Cancelled)
            ));
            assert!(install_with(&root, &tool.spec, |_, path| Ok(fs::write(
                path, b"corrupt"
            )?))
            .is_err());
            assert!(!dest.exists());
            let copy = |_: &Path, path: &Path| -> Result<()> {
                fs::copy(&archive, path)?;
                Ok(())
            };
            let expected = tool
                .spec
                .files
                .insert(filename.into(), "0".repeat(64))
                .unwrap();
            assert!(install_with(&root, &tool.spec, copy).is_err());
            assert!(!dest.exists());
            tool.spec.files.insert(filename.into(), expected);
            drop(install_with(&root, &tool.spec, copy).unwrap());
            assert_eq!(tool.inspect(temp.path()).status, "ready");
            assert!(!dest.join("extra.txt").exists());
            drop(
                install_with(&root, &tool.spec, |_, _| {
                    panic!("cache hit must not download")
                })
                .unwrap(),
            );
        }
    }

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
