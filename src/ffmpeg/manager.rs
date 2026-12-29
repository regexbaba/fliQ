use super::{hidden, system};
use crate::{
    error::{Code, FliqError, Result},
    i18n::Translator,
    notify::MediaProgress,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, IsTerminal, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

const HASH_BUFFER: usize = 1024 * 1024;
static PROGRESS: Mutex<Option<DependencyProgress>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DependencyProgress {
    pub id: String,
    pub stage: &'static str,
    pub done: u64,
    pub total: Option<u64>,
}

fn set_progress(id: &str, stage: &'static str, done: u64, total: Option<u64>) {
    *PROGRESS.lock().unwrap_or_else(PoisonError::into_inner) = Some(DependencyProgress {
        id: id.to_owned(),
        stage,
        done,
        total,
    });
}

fn clear_progress(id: &str) {
    let mut progress = PROGRESS.lock().unwrap_or_else(PoisonError::into_inner);
    if progress.as_ref().is_some_and(|p| p.id == id) {
        *progress = None;
    }
}

struct ProgressGuard<'a>(&'a str);

impl Drop for ProgressGuard<'_> {
    fn drop(&mut self) {
        clear_progress(self.0);
    }
}

/// Current stage and bytes processed for a running optional tool installation.
pub fn dependency_progress() -> Option<DependencyProgress> {
    PROGRESS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

#[derive(Deserialize)]
struct Spec {
    url: String,
    /// Bytes to download, for the progress display.
    size: u64,
    sha256: String,
    files: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Map {
    ffmpeg: Spec,
    pdfium: Spec,
}

pub(super) struct Pack {
    pub(super) bin: PathBuf,
    // Hold verified files open without write/delete sharing through child exit.
    /// What `-encoders` printed, when finding the pack already needed it.
    pub(super) encoders: Option<String>,
    pub(super) _guards: Vec<File>,
}

impl Pack {
    pub(super) fn command(&self, tool: &str) -> Command {
        let mut cmd = hidden(&self.bin.join(tool));
        cmd.current_dir(&self.bin).env_remove("FFREPORT");
        cmd
    }
}

pub(super) fn checked(path: &Path, expected: &str) -> Result<File> {
    checked_with_progress(path, expected, |_| {})
}

fn checked_with_progress(
    path: &Path,
    expected: &str,
    mut on_progress: impl FnMut(u64),
) -> Result<File> {
    let mut file = File::options().read(true).share_mode(1).open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; HASH_BUFFER];
    let mut done = 0u64;
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                hash.update(&buf[..n]);
                done += n as u64;
                on_progress(done);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
    }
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
        encoders: None,
        _guards: guards,
    })
}

#[derive(Clone, Copy)]
enum Consent {
    Settings,
    Notify,
    Console,
}

fn consent(mode: Consent, id: &str) -> Result<bool> {
    if matches!(mode, Consent::Settings) {
        return Ok(true);
    }
    let text = Translator::current();
    let label = text.text(&format!("tool-{id}"));
    if matches!(mode, Consent::Notify) {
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

fn download_with_progress(
    system: &Path,
    archive: &Path,
    spec: &Spec,
    id: &str,
    mut shown: Option<&mut MediaProgress>,
) -> Result<()> {
    let size = Some(spec.size);
    let mut child = hidden(&system.join("curl.exe"))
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
        .spawn()
        .map_err(|e| FliqError::Start("curl", e))?;
    loop {
        let done = fs::metadata(archive).map_or(0, |m| m.len());
        set_progress(id, "download", done, size);
        if let Some(progress) = &mut shown {
            progress.update((done.saturating_mul(100) / spec.size.max(1)).min(100) as usize);
        }
        let cancelled = shown.as_ref().is_some_and(|p| p.cancelled())
            || crate::resources::check_cancelled().is_err();
        if cancelled {
            // It may have ended on its own in the meantime.
            let _ = child.kill();
            child.wait()?;
            return Err(FliqError::Cancelled);
        }
        if let Some(status) = child.try_wait()? {
            let done = fs::metadata(archive).map_or(done, |m| m.len());
            set_progress(id, "download", done, size);
            if !status.success() {
                return Err(FliqError::media(
                    Code::DownloadFailed,
                    format!("Component download failed ({status})"),
                ));
            }
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
}

fn install(root: &Path, spec: &Spec, mode: Consent, id: &str) -> Result<Pack> {
    // Shown until the tool is verified and unpacked.
    let mut shown = None;
    install_with(root, spec, id, |system, archive| {
        if !consent(mode, id)? {
            return Err(FliqError::Cancelled);
        }
        if matches!(mode, Consent::Notify) {
            shown = Some(MediaProgress::download(id, &Translator::current()));
        }
        download_with_progress(system, archive, spec, id, shown.as_mut())
    })
}

// Keep the lock, integrity checks and publication identical for every download.
fn install_with(
    root: &Path,
    spec: &Spec,
    id: &str,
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
    let _progress = ProgressGuard(id);
    let dest = root.join(&spec.sha256);
    if dest.try_exists()? {
        set_progress(id, "verify", 0, None);
        return verify(&dest, spec);
    }
    let temp = tempfile::tempdir_in(root)?;
    let archive = temp.path().join("pack.zip");
    let system =
        PathBuf::from(env::var_os("SystemRoot").ok_or(FliqError::WindowsOnly)?).join("System32");
    download(&system, &archive)?;
    let archive_size = fs::metadata(&archive).ok().map(|m| m.len());
    set_progress(id, "verify", 0, archive_size);
    let _archive_guard = checked_with_progress(&archive, &spec.sha256, |done| {
        set_progress(id, "verify", done, archive_size);
    })?;
    set_progress(id, "unpack", 0, archive_size);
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
    set_progress(id, "unpack", archive_size.unwrap_or(0), archive_size);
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
    set_progress(id, "verify", 0, None);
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
    /// A copy that the user already has, which saves the download.
    fn on_computer(&self) -> Option<Pack> {
        match self.id {
            "ffmpeg" => system::ffmpeg(),
            _ => system::pdfium(self.spec.files.get("pdfium.dll")?),
        }
    }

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
    Ok(components()?.map(|component| {
        let mut found = component.inspect(&base);
        if found.status == "missing" {
            if let Some(pack) = component.on_computer() {
                found.status = "system";
                found.path = pack.bin;
            }
        }
        found
    }))
}

fn load_component(id: &str, mode: Consent) -> Result<Pack> {
    let component = components()?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| FliqError::InvalidMap("Unknown dependency".into()))?;
    let root = local_root()?.join(component.id);
    if !matches!(mode, Consent::Settings) && !root.join(&component.spec.sha256).try_exists()? {
        if let Some(pack) = component.on_computer() {
            return Ok(pack);
        }
    }
    install(&root, &component.spec, mode, component.id)
}

/// Install an optional tool requested from Settings; the click is consent.
pub fn install_dependency(id: &str) -> Result<()> {
    load_component(id, Consent::Settings).map(drop)
}

/// The last refusal or failure of a component. Every file of a selection asks
/// for it, and one answer has to serve them all. A later attempt asks again.
struct Refusal(Option<(Instant, Code, String)>);

impl Refusal {
    const MEMORY: Duration = Duration::from_secs(5);

    fn recall(&mut self) -> Option<FliqError> {
        let (at, code, text) = self
            .0
            .as_mut()
            .filter(|(at, ..)| at.elapsed() < Self::MEMORY)?;
        *at = Instant::now();
        Some(match code {
            Code::Cancelled => FliqError::Cancelled,
            code => FliqError::media(*code, text.clone()),
        })
    }

    fn remember(&mut self, error: FliqError) -> FliqError {
        let text = match &error {
            FliqError::Media(detail) => detail.to_string(),
            error => error.to_string(),
        };
        self.0 = Some((Instant::now(), error.code(), text));
        error
    }
}

fn get_or_try_init<'a, T>(
    cache: &'a OnceLock<T>,
    gate: &Mutex<Refusal>,
    load: impl FnOnce() -> Result<T>,
) -> Result<&'a T> {
    if let Some(value) = cache.get() {
        return Ok(value);
    }
    let mut refusal = gate.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(value) = cache.get() {
        return Ok(value);
    }
    if let Some(error) = refusal.recall() {
        return Err(error);
    }
    let value = load().map_err(|error| refusal.remember(error))?;
    Ok(cache.get_or_init(|| value))
}

pub(super) fn get(windowed: bool) -> Result<&'static Pack> {
    static PACK: OnceLock<Pack> = OnceLock::new();
    static INIT: Mutex<Refusal> = Mutex::new(Refusal(None));
    let mode = if windowed {
        Consent::Notify
    } else {
        Consent::Console
    };
    get_or_try_init(&PACK, &INIT, || load_component("ffmpeg", mode))
}

// Keep the verified DLL open without write or delete sharing for the lifetime
// of pdfium-render's process-wide dynamic bindings.
static PDF: Mutex<Option<Pack>> = Mutex::new(None);

/// PDFium if it is there already. Never asks for a download.
pub(crate) fn pdfium_present() -> Result<PathBuf> {
    let mut cached = PDF.lock().unwrap_or_else(PoisonError::into_inner);
    if cached.is_none() {
        let [_, component] = components()?;
        let root = local_root()?.join(component.id);
        *cached = verify(&root.join(&component.spec.sha256), &component.spec)
            .ok()
            .or_else(|| component.on_computer());
    }
    cached
        .as_ref()
        .map(|pack| pack.bin.join("pdfium.dll"))
        .ok_or_else(|| FliqError::document(Code::PdfEngineLoad, "PDFium: not installed"))
}

pub(crate) fn pdfium_path(windowed: bool) -> Result<PathBuf> {
    static REFUSAL: Mutex<Refusal> = Mutex::new(Refusal(None));
    let mut cached = PDF.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(pack) = cached.as_ref() {
        return Ok(pack.bin.join("pdfium.dll"));
    }
    let mut refusal = REFUSAL.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(error) = refusal.recall() {
        return Err(error);
    }
    let mode = if windowed {
        Consent::Notify
    } else {
        Consent::Console
    };
    match load_component("pdfium", mode).map_err(|error| refusal.remember(error)) {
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
        assert!(install(&temp.path().join(tool.id), &tool.spec, Consent::Console, "").is_err());
        assert_eq!(fs::read(file).unwrap(), b"tampered");
        assert!(matches!(
            install_dependency("../ffmpeg"),
            Err(FliqError::InvalidMap(_))
        ));
    }

    #[test]
    fn cancelling_the_batch_stops_a_download() {
        use std::sync::{atomic::AtomicBool, Arc};
        let temp = tempfile::tempdir().unwrap();
        let [mut tool, _] = components().unwrap();
        tool.spec.url = "https://example.invalid/pack.zip".into();
        let system = PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32");
        let archive = temp.path().join("pack.zip");
        let result = thread::spawn(move || {
            crate::resources::cancel_with(Arc::new(AtomicBool::new(true)));
            download_with_progress(&system, &archive, &tool.spec, "test-cancel", None)
        })
        .join()
        .unwrap();
        assert!(matches!(result, Err(FliqError::Cancelled)));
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
                install_with(&root, &tool.spec, tool.id, |_, _| Err(FliqError::Cancelled)),
                Err(FliqError::Cancelled)
            ));
            assert!(
                install_with(&root, &tool.spec, tool.id, |_, path| Ok(fs::write(
                    path, b"corrupt"
                )?))
                .is_err()
            );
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
            assert!(install_with(&root, &tool.spec, tool.id, copy).is_err());
            assert!(!dest.exists());
            tool.spec.files.insert(filename.into(), expected);
            drop(install_with(&root, &tool.spec, tool.id, copy).unwrap());
            assert_eq!(tool.inspect(temp.path()).status, "ready");
            assert!(!dest.join("extra.txt").exists());
            drop(
                install_with(&root, &tool.spec, tool.id, |_, _| {
                    panic!("cache hit must not download")
                })
                .unwrap(),
            );
        }
    }

    #[test]
    fn get_retries_failures_and_serializes_threads() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let cache = OnceLock::new();
        let gate = Mutex::new(Refusal(None));
        assert!(matches!(
            get_or_try_init(&cache, &gate, || Err::<u32, _>(FliqError::Cancelled)),
            Err(FliqError::Cancelled)
        ));
        assert!(cache.get().is_none());
        // The other files of the selection do not ask the same question again.
        assert!(matches!(
            get_or_try_init(&cache, &gate, || panic!("asked twice")),
            Err::<&u32, _>(FliqError::Cancelled)
        ));
        let forget = || {
            let past = Instant::now().checked_sub(Refusal::MEMORY).unwrap();
            gate.lock().unwrap().0.as_mut().unwrap().0 = past;
        };
        forget();
        assert!(
            get_or_try_init(&cache, &gate, || Err::<u32, _>(FliqError::media(
                Code::DownloadFailed,
                "failed"
            )))
            .is_err()
        );
        assert!(cache.get().is_none());
        forget();

        let calls = AtomicUsize::new(0);
        let active = AtomicUsize::new(0);
        let (a, b) = thread::scope(|scope| {
            let run = || {
                get_or_try_init(&cache, &gate, || {
                    assert_eq!(active.fetch_add(1, Ordering::SeqCst), 0);
                    calls.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(20));
                    active.fetch_sub(1, Ordering::SeqCst);
                    Ok(42)
                })
            };
            let first = scope.spawn(run);
            let second = scope.spawn(run);
            (
                first.join().unwrap().unwrap(),
                second.join().unwrap().unwrap(),
            )
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(*a, 42);
        assert!(std::ptr::eq(a, b));
        assert_eq!(
            *get_or_try_init(&cache, &gate, || panic!("cache hit must not reload")).unwrap(),
            42
        );
    }

    #[test]
    fn checked_hashes_across_large_buffer_and_reports_progress() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("blob.bin");
        let data = vec![b'a'; HASH_BUFFER + 123];
        fs::write(&path, &data).unwrap();
        let expected = format!("{:x}", Sha256::digest(&data));
        let mut updates = Vec::new();
        let _guard = checked_with_progress(&path, &expected, |done| updates.push(done)).unwrap();
        assert!(updates.len() <= 2, "{updates:?}");
        assert_eq!(updates.last().copied(), Some(data.len() as u64));
        assert!(updates.windows(2).all(|w| w[0] < w[1]));
        assert!(checked_with_progress(&path, &"0".repeat(64), |_| {}).is_err());
    }

    #[test]
    fn settings_consent_skips_prompt_and_progress_serializes() {
        assert!(consent(Consent::Settings, "ffmpeg").unwrap());
        let json = serde_json::to_value(DependencyProgress {
            id: "ffmpeg".into(),
            stage: "download",
            done: 128,
            total: None,
        })
        .unwrap();
        assert_eq!(json["id"], "ffmpeg");
        assert_eq!(json["stage"], "download");
        assert_eq!(json["done"], 128);
        assert!(json["total"].is_null());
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
