//! Opt-in Windows update checks. Release metadata never supplies a command or URL.
use anyhow::{ensure, Context, Result};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const FEED: &str = "https://api.github.com/repos/regexbaba/fliQ/releases?per_page=30";
const PAGE: &str = "https://github.com/regexbaba/fliQ/releases";
const MAX_SETUP: u64 = 128 * 1024 * 1024;
const INTERVAL: u64 = 24 * 60 * 60;
static BUSY: Mutex<()> = Mutex::new(());

#[derive(Default, Serialize, Deserialize)]
struct Preferences {
    automatic: bool,
    checked: u64,
    available: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    current: &'static str,
    automatic: bool,
    can_install: bool,
    due: bool,
    available: Option<String>,
}

fn prefs_path() -> Result<PathBuf> {
    Ok(crate::config::config_dir()
        .context("Missing config directory")?
        .join("updates.json"))
}

fn read_prefs() -> Result<Preferences> {
    match fs::read(prefs_path()?) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(e) => Err(e.into()),
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn eligible(current: &Version, tag: &str) -> Option<Version> {
    let v = Version::parse(tag.strip_prefix('v')?).ok()?;
    (v.build.is_empty()
        && (!current.pre.is_empty() || v.pre.is_empty())
        && v.cmp_precedence(current).is_gt())
    .then_some(v)
}

impl Preferences {
    fn due(&self, time: u64) -> bool {
        self.automatic
            && (self.checked == 0
                || self.checked > time
                || time.saturating_sub(self.checked) >= INTERVAL)
    }

    fn available_version(&self) -> Option<&str> {
        let current = Version::parse(CURRENT).unwrap();
        self.available
            .as_deref()
            .filter(|v| eligible(&current, &format!("v{v}")).is_some())
    }

    fn state(self, time: u64, can_install: bool) -> State {
        let available = self.available_version().map(str::to_owned);
        State {
            current: CURRENT,
            automatic: self.automatic,
            can_install,
            due: self.due(time),
            available,
        }
    }

    fn state_with(self, time: u64, is_installed: impl FnOnce() -> bool) -> State {
        // Skip the PowerShell signature check unless an eligible update is stored.
        let can_install = self.available_version().is_some() && is_installed();
        self.state(time, can_install)
    }

    fn save(&self) -> Result<()> {
        Ok(crate::config::write_atomic(
            &prefs_path()?,
            &serde_json::to_vec(self)?,
        )?)
    }
}

pub fn state() -> Result<State> {
    Ok(read_prefs()?.state_with(now(), || installed().is_ok()))
}

pub fn automatic(enabled: bool) -> Result<State> {
    let _guard = BUSY
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Update already in progress"))?;
    let mut prefs = read_prefs()?;
    prefs.automatic = enabled;
    prefs.save()?;
    Ok(prefs.state_with(now(), || installed().is_ok()))
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

fn candidate(current: &Version, releases: Vec<Release>) -> Option<(Version, Asset)> {
    releases
        .into_iter()
        .filter_map(|release| {
            let version = eligible(current, &release.tag_name)?;
            if release.draft || release.prerelease == version.pre.is_empty() {
                return None;
            }
            let expected = format!("fliq-{version}-setup-x64.exe");
            let asset = release
                .assets
                .into_iter()
                .find(|a| a.name == expected && (1..=MAX_SETUP).contains(&a.size))?;
            Some((version, asset))
        })
        .max_by(|a, b| a.0.cmp_precedence(&b.0))
}

fn system(program: &str) -> Result<Command> {
    let root = PathBuf::from(std::env::var_os("SystemRoot").context("Missing Windows directory")?);
    let mut cmd = Command::new(root.join("System32").join(program));
    cmd.creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(cmd)
}

fn download(url: &str, path: &Path, limit: u64, seconds: &str) -> Result<()> {
    let status = system("curl.exe")?
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "10",
            "--max-time",
            seconds,
            "--max-filesize",
            &limit.to_string(),
            "--user-agent",
            concat!("fliQ/", env!("CARGO_PKG_VERSION")),
            "--output",
        ])
        .arg(path)
        .arg(url)
        .status()?;
    ensure!(
        status.success() && fs::metadata(path)?.len() <= limit,
        "Download failed"
    );
    Ok(())
}

fn latest() -> Result<Option<(Version, Asset)>> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("releases.json");
    download(FEED, &path, 4 * 1024 * 1024, "25")?;
    Ok(candidate(
        &Version::parse(CURRENT)?,
        serde_json::from_slice(&fs::read(path)?)?,
    ))
}

pub fn check(automatic: bool) -> Result<Option<String>> {
    let _guard = BUSY
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Update already in progress"))?;
    let mut prefs = read_prefs()?;
    if automatic {
        ensure!(prefs.due(now()), "Automatic check is not due");
    }
    // Count a failed attempt as well, so offline launches do not repeatedly retry.
    prefs.checked = now();
    prefs.save()?;
    let result = latest()?.map(|(v, _)| v.to_string());
    // Preserve a preference changed by another Settings window during the request.
    let mut prefs = read_prefs()?;
    prefs.available.clone_from(&result);
    prefs.save()?;
    Ok(result)
}

pub fn release_page() -> Result<()> {
    let prefs = read_prefs().unwrap_or_default();
    open_page(&release_url(prefs.available_version()))
}

fn release_url(version: Option<&str>) -> String {
    match version {
        Some(version) => format!("{PAGE}/tag/v{version}"),
        None => PAGE.to_owned(),
    }
}

/// Open the website's explanation of an error code. Only known codes reach it.
pub fn error_page(language: &str, code: &str) -> Result<()> {
    start(&error_url(language, code)?)
}

fn error_url(language: &str, code: &str) -> Result<String> {
    use crate::error::{help_url, Code};
    let known = Code::ALL.iter().find(|known| known.to_string() == code);
    ensure!(known.is_some(), "Unknown error code");
    Ok(help_url(language, known.copied()))
}

/// Open a project page in the default browser. The address is quoted for
/// PowerShell, so it may only contain characters that cannot end the quote.
pub(crate) fn open_page(url: &str) -> Result<()> {
    ensure!(project_url(url), "Unexpected page address");
    start(url)
}

fn start(target: &str) -> Result<()> {
    let status = system(r"WindowsPowerShell\v1.0\powershell.exe")?
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!("Start-Process '{target}'"),
        ])
        .status()?;
    ensure!(status.success(), "Could not open the page");
    Ok(())
}

fn project_url(url: &str) -> bool {
    url.starts_with("https://github.com/regexbaba/fliQ/")
        && url
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~:/?&=%".contains(&b))
}

/// The running Settings executable, if it belongs to the registered installation.
pub(crate) fn installed_exe() -> Result<PathBuf> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{A079C09B-91A4-4792-A0D8-2923870D7490}_is1")?;
    let folder: String = key.get_value("InstallLocation")?;
    let exe = std::env::current_exe()?.canonicalize()?;
    ensure!(
        Path::new(&folder)
            .join("fliq-settings.exe")
            .canonicalize()?
            == exe,
        "Portable installation"
    );
    Ok(exe)
}

fn installed() -> Result<PathBuf> {
    let exe = installed_exe()?;
    verify_signature(&exe, None)?;
    Ok(exe)
}

fn verify_signature(app: &Path, setup: Option<(&Path, &str)>) -> Result<()> {
    let mut cmd = system(r"WindowsPowerShell\v1.0\powershell.exe")?;
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        include_str!("verify-update.ps1"),
    ])
    .env("FLIQ_CURRENT_EXE", app)
    .env_remove("FLIQ_SETUP_EXE")
    .env_remove("FLIQ_SETUP_VERSION");
    if let Some((path, version)) = setup {
        cmd.env("FLIQ_SETUP_EXE", path)
            .env("FLIQ_SETUP_VERSION", version);
    }
    ensure!(cmd.status()?.success(), "Authenticode verification failed");
    Ok(())
}

fn checked_file(path: &Path, asset: &Asset) -> Result<File> {
    let mut file = File::options().read(true).share_mode(1).open(path)?;
    ensure!(
        file.metadata()?.len() == asset.size,
        "Incorrect installer size"
    );
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    let digest = format!("sha256:{:x}", hash.finalize());
    ensure!(
        asset.digest.as_ref() == Some(&digest),
        "Missing or incorrect installer digest"
    );
    Ok(file)
}

pub fn install(version: &str) -> Result<()> {
    let _guard = BUSY
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Update already in progress"))?;
    let app = installed()?;
    let (latest, asset) = latest()?.context("No update")?;
    ensure!(
        latest.to_string() == version && asset.digest.is_some(),
        "Release changed"
    );
    let dir = tempfile::Builder::new().prefix("fliQ-update-").tempdir()?;
    let setup = dir.path().join(&asset.name);
    download(
        &format!("{PAGE}/download/v{latest}/{}", asset.name),
        &setup,
        asset.size,
        "300",
    )?;
    // Hold the same file without write/delete sharing until Windows starts it.
    let _guard_file = checked_file(&setup, &asset)?;
    verify_signature(&app, Some((&setup, version)))?;
    let mut child = Command::new(&setup).current_dir(dir.path()).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
        drop(dir);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Release {
        Release {
            tag_name: format!("v{version}"),
            draft: false,
            prerelease: version.contains('-'),
            assets: vec![Asset {
                name: format!("fliq-{version}-setup-x64.exe"),
                size: 12,
                digest: None,
            }],
        }
    }

    #[test]
    fn next_beta_is_offered_only_to_older_prerelease_installations() {
        let next = "0.3.0-beta.9";
        let feed = || vec![release(next), release("0.3.0-beta.8")];
        let first = Version::parse("0.3.0-beta.5").unwrap();
        assert_eq!(candidate(&first, feed()).unwrap().0.to_string(), next);
        for current in ["0.1.0", next, "0.3.0-beta.10", "0.3.0"] {
            assert!(candidate(&Version::parse(current).unwrap(), feed()).is_none());
        }
    }

    #[test]
    fn beta_upgrades_preview_without_crossing_the_stable_channel() {
        let preview = Version::parse("0.2.0-preview.3").unwrap();
        let stable = Version::parse("0.1.0").unwrap();
        let beta = "0.3.0-beta.1";
        let releases = || vec![release("0.2.0-preview.3"), release(beta)];
        assert_eq!(candidate(&preview, releases()).unwrap().0.to_string(), beta);
        assert!(candidate(&stable, releases()).is_none());
        let mut mislabeled = release(beta);
        mislabeled.prerelease = false;
        assert!(candidate(&preview, vec![mislabeled]).is_none());
        let installed = Version::parse(beta).unwrap();
        assert!(candidate(&installed, releases()).is_none());
        assert!(candidate(&installed, vec![release("0.3.0")]).is_some());
    }

    #[test]
    fn selects_newer_versions_by_channel_and_semver() {
        let releases = || {
            vec![
                release("2.0.0-preview.2"),
                release("1.1.0"),
                release("2.0.0-preview.10"),
                release("0.9.0"),
            ]
        };
        let stable = Version::parse("1.0.0").unwrap();
        assert_eq!(
            candidate(&stable, releases()).unwrap().0.to_string(),
            "1.1.0"
        );
        let preview = Version::parse("1.0.0-preview.1").unwrap();
        assert_eq!(
            candidate(&preview, releases()).unwrap().0.to_string(),
            "2.0.0-preview.10"
        );
        assert_eq!(
            candidate(&preview, vec![release("1.0.0")]).unwrap().0,
            stable
        );
        let mut draft = release("4.0.0");
        draft.draft = true;
        let mut wrong = release("3.0.0");
        wrong.assets[0].name = "unknown.exe".into();
        let mut huge = release("3.0.1");
        huge.assets[0].size = MAX_SETUP + 1;
        let mut inconsistent = release("4.1.0");
        inconsistent.prerelease = true;
        assert!(candidate(
            &stable,
            vec![
                draft,
                wrong,
                huge,
                inconsistent,
                release("1.0.0"),
                release("0.8.1"),
                release("1.2.0+build"),
                release("../new")
            ]
        )
        .is_none());
    }

    #[test]
    fn signature_check_runs_only_when_an_update_is_available() {
        for available in [None, Some(CURRENT.into()), Some("not-a-version".into())] {
            let state = Preferences {
                available,
                ..Preferences::default()
            }
            .state_with(0, || {
                panic!("signature check must not run without an update")
            });
            assert!(!state.can_install);
            assert!(state.available.is_none());
        }
        let prefs = || Preferences {
            available: Some("999.0.0".into()),
            ..Preferences::default()
        };
        let mut checks = 0;
        let state = prefs().state_with(0, || {
            checks += 1;
            true
        });
        assert_eq!(checks, 1);
        assert!(state.can_install);
        assert_eq!(state.available.as_deref(), Some("999.0.0"));
        assert!(!prefs().state_with(0, || false).can_install);
    }

    #[test]
    fn no_automatic_network_without_consent_or_before_interval() {
        assert!(!Preferences::default().state(INTERVAL * 2, false).due);
        let prefs = || Preferences {
            automatic: true,
            checked: INTERVAL,
            available: None,
        };
        assert!(!prefs().state(INTERVAL * 2 - 1, false).due);
        assert!(prefs().state(INTERVAL * 2, false).due);
        assert!(prefs().state(1, false).due);
        let prefs = Preferences {
            available: Some(CURRENT.into()),
            ..prefs()
        };
        assert!(prefs.state(INTERVAL, false).available.is_none());
    }

    #[test]
    fn opens_only_quotable_project_pages() {
        assert!(project_url(&release_url(None)));
        assert!(project_url(&release_url(Some("1.2.3-beta.4"))));
        for url in [
            "https://github.com/regexbaba/fliQ-fake/releases",
            "https://github.com/regexbaba/fliQ/releases'; calc '",
            "https://github.com/regexbaba/fliQ/releases\u{2019}",
            "https://github.com/regexbaba/fliQ/a b",
            "http://github.com/regexbaba/fliQ/releases",
        ] {
            assert!(!project_url(url), "{url}");
            assert!(open_page(url).is_err(), "{url}");
        }
    }

    #[test]
    fn explains_only_known_error_codes() {
        assert_eq!(
            error_url("tr", "FQ-103").unwrap(),
            "https://fliqconvert.vercel.app/tr/errors#FQ-103"
        );
        assert!(error_url("'; calc '", "FQ-103").unwrap().contains("/en/"));
        for code in ["", "FQ-0", "103", "FQ-103'; calc '"] {
            assert!(error_url("en", code).is_err(), "{code}");
        }
    }

    #[test]
    fn reports_a_failed_launch() {
        assert!(start(r"C:\fliq-missing\no-such-file.exe").is_err());
    }

    #[test]
    fn requires_size_digest_and_authenticode() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fliq fake.exe");
        fs::write(&path, b"fixture").unwrap();
        let mut asset = Asset {
            name: "fake.exe".into(),
            size: 7,
            digest: None,
        };
        assert!(checked_file(&path, &asset).is_err());
        asset.digest = Some(format!("sha256:{:x}", Sha256::digest(b"fixture")));
        let guard = checked_file(&path, &asset).unwrap();
        assert!(fs::write(&path, b"changed").is_err());
        assert!(verify_signature(&path, None).is_err());
        drop(guard);
        fs::write(&path, b"changed").unwrap();
        assert!(checked_file(&path, &asset).is_err());
        fs::write(&path, b"truncated").unwrap();
        assert!(checked_file(&path, &asset).is_err());
    }

    #[test]
    #[ignore = "requires GitHub network access"]
    fn live_release_feed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("feed.json");
        download(FEED, &path, 4 * 1024 * 1024, "25").unwrap();
        let releases = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let (_, asset) = candidate(&Version::parse("0.0.0-preview.0").unwrap(), releases).unwrap();
        assert!(asset.digest.unwrap().starts_with("sha256:"));
    }
}
