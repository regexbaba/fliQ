use crate::{
    convert::{Action, Operation},
    error::{FliqError, Result},
    log,
    queue::Task,
};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use tauri_winrt_notification::Toast;
use windows::{
    core::{Result as WinResult, HSTRING},
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{
        NotificationData, NotificationSetting, NotificationUpdateResult, ToastNotification,
        ToastNotificationManager,
    },
};

const APP_ID: &str = "fliQ.fliQ";
const PROGRESS_TAG: &str = "fliq-progress";
const ACTION_LIFETIME: Duration = Duration::from_secs(7 * 86400);

fn action_dir() -> Result<PathBuf> {
    let base = env::var_os("LOCALAPPDATA").ok_or(FliqError::InvalidAction)?;
    Ok(PathBuf::from(base).join("fliQ").join("actions"))
}

fn valid_token(s: &str) -> bool {
    s.len() == 24 && s.bytes().all(|c| c.is_ascii_alphanumeric())
}

fn expired(path: &Path) -> bool {
    path.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_none_or(|age| age > ACTION_LIFETIME)
}

// A protocol activation can arrive after the worker exits. Never take an
// arbitrary path from a URL. Resolve only short-lived local output tokens.
fn save_action(dir: &Path, output: &Path) -> Result<String> {
    fs::create_dir_all(dir)?;
    for entry in fs::read_dir(dir)?.flatten() {
        if valid_token(&entry.file_name().to_string_lossy()) && expired(&entry.path()) {
            let _ = fs::remove_file(entry.path());
        }
    }
    let mut file = tempfile::Builder::new()
        .prefix("")
        .rand_bytes(24)
        .tempfile_in(dir)?;
    file.write_all(output.to_str().ok_or(FliqError::InvalidAction)?.as_bytes())?;
    let token = file
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| valid_token(s))
        .ok_or(FliqError::InvalidAction)?
        .to_owned();
    file.keep().map_err(|e| e.error)?;
    Ok(format!("fliq-open:{token}"))
}

fn resolve(dir: &Path, uri: &str) -> Result<PathBuf> {
    let token = uri
        .strip_prefix("fliq-open:")
        .filter(|s| valid_token(s))
        .ok_or(FliqError::InvalidAction)?;
    let record = dir.join(token);
    if expired(&record) {
        return Err(FliqError::InvalidAction);
    }
    let path = PathBuf::from(fs::read_to_string(record)?);
    if !path.is_absolute() || !path.is_file() {
        return Err(FliqError::InvalidAction);
    }
    Ok(path)
}

pub(crate) fn reveal(uri: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let path = resolve(&action_dir()?, uri)?;
    let windows = env::var_os("SystemRoot").ok_or(FliqError::InvalidAction)?;
    Command::new(PathBuf::from(windows).join("explorer.exe"))
        .raw_arg(format!(r#"/select,"{}""#, path.display()))
        .spawn()?;
    Ok(())
}

fn toast(xml: &str) -> WinResult<ToastNotification> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    ToastNotification::CreateToastNotification(&doc)
}

fn progress_data(done: usize, total: usize) -> WinResult<NotificationData> {
    let data = NotificationData::new()?;
    data.SetSequenceNumber(done as u32 + 1)?;
    let values = data.Values()?;
    values.Insert(
        &"fraction".into(),
        &HSTRING::from((done as f64 / total as f64).to_string()),
    )?;
    values.Insert(&"count".into(), &HSTRING::from(format!("{done}/{total}")))?;
    Ok(data)
}

fn progress_toast(data: &NotificationData) -> WinResult<ToastNotification> {
    // Bind both values so UpdateWithTag changes the existing toast in place.
    let item = toast(
        r#"<toast><visual><binding template="ToastGeneric"><text>fliQ</text><progress status="Converting files" value="{fraction}" valueStringOverride="{count}"/></binding></visual><audio silent="true"/></toast>"#,
    )?;
    item.SetTag(&PROGRESS_TAG.into())?;
    item.SetData(data)?;
    Ok(item)
}

fn progress(done: usize, total: usize) -> WinResult<()> {
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&APP_ID.into())?;
    let tag = HSTRING::from(PROGRESS_TAG);
    let data = progress_data(done, total)?;
    if done == 0 {
        notifier.Show(&progress_toast(&data)?)?;
    } else if notifier.UpdateWithTag(&data, &tag)? != NotificationUpdateResult::Succeeded {
        return Err(windows::core::Error::new(
            windows::core::HRESULT(0x80004005u32 as i32),
            "Progress notification unavailable",
        ));
    }
    Ok(())
}

fn action_toast(message: &str, uri: &str) -> WinResult<ToastNotification> {
    // Tauri's foreground callbacks cannot survive the three-second idle exit.
    // Only generated counts, format names and alphanumeric tokens enter XML.
    toast(&format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>fliQ</text><text>{message}</text></binding></visual><actions><action content="Open folder" activationType="protocol" arguments="{uri}"/></actions></toast>"#
    ))
}

fn summary(message: &str, output: Option<&Path>) -> std::result::Result<(), String> {
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&APP_ID.into())
        .map_err(|e| e.to_string())?;
    if notifier.Setting().map_err(|e| e.to_string())? != NotificationSetting::Enabled {
        return Err("Windows notifications are disabled".into());
    }
    if let Some(output) = output {
        let uri = action_dir()
            .and_then(|dir| save_action(&dir, output))
            .map_err(|e| e.to_string())?;
        let result = action_toast(message, &uri).and_then(|item| notifier.Show(&item));
        match result {
            Ok(()) => return Ok(()),
            Err(error) => log::report(&format!("{message} (folder action unavailable: {error})")),
        }
    }
    Toast::new(APP_ID)
        .title("fliQ")
        .text1(message)
        .show()
        .map_err(|e| e.to_string())
}

#[derive(Default)]
pub(crate) struct Batch {
    total: usize,
    done: usize,
    failed: usize,
    skipped: usize,
    first: Option<(usize, PathBuf, Operation)>,
    mixed: bool,
    progress: bool,
    enabled: bool,
    last_update: Option<Instant>,
}

impl Batch {
    pub fn new(total: usize, enabled: bool) -> Self {
        let mut batch = Self {
            total,
            enabled,
            ..Self::default()
        };
        if enabled && total > 20 && env::var_os("FLIQ_TEST_SESSION").is_none() {
            match progress(0, total) {
                Ok(()) => batch.progress = true,
                Err(err) => log::report(&format!("Progress unavailable: {err}")),
            }
        }
        batch
    }

    pub fn complete(&self) -> bool {
        self.done == self.total
    }

    pub fn record(&mut self, index: usize, task: &Task, result: Result<PathBuf>) {
        self.done += 1;
        match result {
            Err(e) => {
                self.failed += 1;
                log::report(&format!("✗ {}: {e}", task.file.display()));
            }
            Ok(out) if out == task.file => {
                self.skipped += 1;
                let _ = writeln!(
                    std::io::stdout(),
                    "✓ {}: {}",
                    out.display(),
                    task.to.skip_reason()
                );
            }
            Ok(out) => {
                let _ = writeln!(
                    std::io::stdout(),
                    "✓ {} → {}",
                    task.file.display(),
                    out.display()
                );
                if let Some((_, _, to)) = &self.first {
                    self.mixed |= *to != task.to;
                }
                if self
                    .first
                    .as_ref()
                    .is_none_or(|(first, _, _)| index < *first)
                {
                    self.first = Some((index, out, task.to));
                }
            }
        }
        if self.progress
            && (self.complete()
                || self
                    .last_update
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(150)))
        {
            if let Err(e) = progress(self.done, self.total) {
                self.progress = false;
                log::report(&e.to_string());
            }
            self.last_update = Some(Instant::now());
        }
    }

    fn message(&self) -> String {
        let count = self.done - self.failed - self.skipped;
        let (verb, suffix) = match self.first.as_ref().map(|entry| entry.2) {
            _ if self.mixed => ("processed", String::new()),
            Some(Operation::Action(Action::Strip)) => ("cleaned", String::new()),
            Some(Operation::Action(Action::Compress)) => ("compressed", String::new()),
            Some(Operation::Convert(to)) => (
                "converted",
                format!(" to {}", to.extension().to_ascii_uppercase()),
            ),
            None => ("processed", String::new()),
        };
        if self.skipped > 0 {
            return format!(
                "{count} {verb}, {} failed, {} skipped",
                self.failed, self.skipped
            );
        }
        if self.failed > 0 {
            return format!("{count} {verb}, {} failed", self.failed);
        }
        format!(
            "{count} {} {verb}{suffix}",
            if count == 1 { "file" } else { "files" }
        )
    }

    pub fn summarize(&self) {
        if !self.enabled {
            return;
        }
        let message = self.message();
        if env::var_os("FLIQ_TEST_SESSION").is_some() {
            log::report(&message);
            return;
        }
        if self.progress {
            let _ = ToastNotificationManager::History().and_then(|history| {
                history.RemoveGroupedTagWithId(
                    &PROGRESS_TAG.into(),
                    &HSTRING::new(),
                    &APP_ID.into(),
                )
            });
        }
        if let Err(e) = summary(
            &message,
            self.first.as_ref().map(|(_, path, _)| path.as_path()),
        ) {
            log::report(&format!("{message} (toast failed: {e})"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn creates_progress_and_protocol_toasts_without_showing_them() -> WinResult<()> {
        let data = progress_data(25, 50)?;
        assert_eq!(data.SequenceNumber()?, 26);
        assert_eq!(
            data.Values()?.Lookup(&"count".into())?.to_string_lossy(),
            "25/50"
        );
        assert_eq!(
            data.Values()?.Lookup(&"fraction".into())?.to_string_lossy(),
            "0.5"
        );
        let item = progress_toast(&data)?;
        assert_eq!(item.Tag()?.to_string_lossy(), PROGRESS_TAG);
        let summary = action_toast("50 files converted to PNG", "fliq-open:example")?;
        let xml = summary.Content()?.GetXml()?.to_string_lossy();
        assert!(xml.contains("Open folder") && xml.contains("fliq-open:example"));
        Ok(())
    }
    #[test]
    fn folder_action_is_opaque_and_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a b,ç.png");
        fs::write(&path, b"test").unwrap();
        let uri = save_action(dir.path(), &path).unwrap();
        assert_eq!(resolve(dir.path(), &uri).unwrap(), path);
        for bad in [
            "fliq-open:../test",
            "fliq-open:C:/file.png",
            "https://example.com",
        ] {
            assert!(resolve(dir.path(), bad).is_err());
        }
    }
    #[test]
    fn summary_counts_and_first_input_order() {
        let mut batch = Batch::new(2, true);
        let task = Task {
            file: "input.webp".into(),
            to: Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        batch.record(1, &task, Ok("second.png".into()));
        batch.record(0, &task, Ok("first.png".into()));
        assert!(batch.complete());
        assert_eq!(batch.first.as_ref().unwrap().1, PathBuf::from("first.png"));
        assert_eq!(batch.message(), "2 files converted to PNG");
        batch.failed = 1;
        assert_eq!(batch.message(), "1 converted, 1 failed");
    }
}
