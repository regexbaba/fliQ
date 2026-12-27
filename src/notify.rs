#[path = "notify_media.rs"]
mod media;
use crate::{
    convert::{animation, jpeg_end, Action, Operation, RunOutput},
    error::{Code, FliqError, Result},
    formats::Format,
    i18n::Translator,
    log,
    queue::Task,
};
pub(crate) use media::{download_consent, MediaProgress};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tauri_winrt_notification::Toast;
use windows::{
    core::{Result as WinResult, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Win32::Foundation::{ERROR_NOT_FOUND, E_FAIL},
    UI::Notifications::{
        NotificationData, NotificationSetting, ToastNotification, ToastNotificationManager,
        ToastNotifier,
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
    if !path.is_absolute() || !(path.is_file() || path.is_dir()) {
        return Err(FliqError::InvalidAction);
    }
    Ok(path)
}

/// Open the folder of `path` in Explorer with the file selected.
pub(crate) fn select_in_explorer(path: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let windows = env::var_os("SystemRoot").ok_or(FliqError::InvalidAction)?;
    Command::new(PathBuf::from(windows).join("explorer.exe"))
        .raw_arg(format!(r#"/select,"{}""#, path.display()))
        .spawn()?;
    Ok(())
}

pub(crate) fn reveal(uri: &str) -> Result<()> {
    if uri == DETAILS_URI {
        Command::new(settings_program().ok_or(FliqError::InvalidAction)?).spawn()?;
        return Ok(());
    }
    select_in_explorer(&resolve(&action_dir()?, uri)?)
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

fn progress_toast(data: &NotificationData, text: &Translator) -> WinResult<ToastNotification> {
    // Bind both values so UpdateWithTag changes the existing toast in place.
    let status = xml_escape(&text.text("notify-converting-files"));
    let cancel = xml_escape(&text.text("notify-cancel"));
    let item = toast(&format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>fliQ</text><progress status="{status}" value="{{fraction}}" valueStringOverride="{{count}}"/></binding></visual><actions><action content="{cancel}" arguments="cancel"/></actions><audio silent="true"/></toast>"#
    ))?;
    item.SetTag(&PROGRESS_TAG.into())?;
    item.SetData(data)?;
    Ok(item)
}

/// Settings opens on the Operation center when there is something to show.
const DETAILS_URI: &str = "fliq-open:activity";

fn settings_program() -> Option<PathBuf> {
    let program = env::current_exe().ok()?.with_file_name("fliq-settings.exe");
    program.is_file().then_some(program)
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn missing_tool_toast(name: &str, url: &str, text: &Translator) -> WinResult<ToastNotification> {
    let message = xml_escape(&text.fill("notify-install", &[("tool", name.into())]));
    let button = xml_escape(&text.text("notify-download"));
    let url = xml_escape(url);
    toast(&format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>fliQ</text><text>{message}</text></binding></visual><actions><action content="{button}" activationType="protocol" arguments="{url}"/></actions></toast>"#
    ))
}

fn action_toast(
    message: &str,
    actions: &[(&str, &str)],
    text: &Translator,
) -> WinResult<ToastNotification> {
    // Tauri's foreground callbacks cannot survive the three-second idle exit.
    let message = xml_escape(message);
    let actions: String = actions
        .iter()
        .map(|(label, uri)| {
            let label = xml_escape(&text.text(label));
            format!(r#"<action content="{label}" activationType="protocol" arguments="{uri}"/>"#)
        })
        .collect();
    toast(&format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>fliQ</text><text>{message}</text></binding></visual><actions>{actions}</actions></toast>"#
    ))
}

/// Ready to show, unless the user turned notifications off.
fn notifier() -> windows::core::Result<ToastNotifier> {
    let refuse = |reason: &str| Err(windows::core::Error::new(E_FAIL, reason));
    if env::var_os("FLIQ_TEST_SESSION").is_some() {
        return refuse("Tests show no notifications");
    }
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&APP_ID.into())?;
    match notifier.Setting() {
        Ok(NotificationSetting::Enabled) => Ok(notifier),
        Ok(_) => refuse("Windows notifications are disabled"),
        // Windows has no setting for an app before its first notification.
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(notifier),
        Err(e) => Err(e),
    }
}

fn summary(
    message: &str,
    output: Option<&Path>,
    details: bool,
    text: &Translator,
) -> std::result::Result<(), String> {
    let notifier = notifier().map_err(|e| e.to_string())?;
    let mut actions = Vec::new();
    if details && settings_program().is_some() {
        actions.push(("notify-details", DETAILS_URI));
    }
    let uri = output
        .map(|output| action_dir().and_then(|dir| save_action(&dir, output)))
        .transpose()
        .map_err(|e| e.to_string())?;
    if let Some(uri) = &uri {
        actions.push(("notify-open", uri));
    }
    if !actions.is_empty() {
        let result = action_toast(message, &actions, text).and_then(|item| notifier.Show(&item));
        match result {
            Ok(()) => return Ok(()),
            Err(error) => log::report(&format!("Notification actions unavailable: {error}")),
        }
    }
    Toast::new(APP_ID)
        .title("fliQ")
        .text1(message)
        .show()
        .map_err(|e| e.to_string())
}

/// Decimal units with one digit after the point, like the size limits in Settings.
fn file_size(locale: &str, bytes: u64) -> String {
    let (value, unit) = match bytes {
        0..=999_000 => (bytes.div_ceil(1000) as f64, "KB"),
        999_001..=999_949_999 => (bytes as f64 / 1e6, "MB"),
        _ => (bytes as f64 / 1e9, "GB"),
    };
    let number = ((value * 10.0).round() / 10.0).to_string();
    let number = if locale == "tr" {
        number.replace('.', ",")
    } else {
        number
    };
    format!("{number} {unit}")
}

const SLOW: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Batch {
    total: usize,
    done: usize,
    combined: usize,
    missing: std::collections::BTreeSet<(&'static str, &'static str)>,
    failed: usize,
    cancelled: usize,
    codes: Vec<Code>,
    remuxed: usize,
    stills: usize,
    partial: usize,
    /// Bytes before and after, over all files that have both.
    sizes: (u64, u64),
    skipped: usize,
    reasons: Vec<String>,
    first: Option<(usize, PathBuf, Operation)>,
    mixed: bool,
    progress: Option<media::Dialog>,
    cancel: Arc<AtomicBool>,
    started: Option<Instant>,
    enabled: bool,
    /// Pictures need no optional tool, so progress cannot cover a question.
    pub pictures: bool,
    last_update: Option<Instant>,
    text: Translator,
}

impl Batch {
    pub fn new(total: usize, enabled: bool, locale: &str) -> Self {
        let mut batch = Self {
            total,
            enabled,
            started: Some(Instant::now()),
            text: Translator::new(locale),
            ..Self::default()
        };
        if total > 20 {
            batch.show_progress();
        }
        batch
    }

    /// Set when the user cancels. Files that have not started yet are skipped.
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// When a selection of pictures counts as slow, even if no file has finished.
    pub fn progress_at(&self) -> Option<Instant> {
        self.started
            .filter(|_| self.pictures && self.total > 1)
            .map(|started| started + SLOW)
    }

    pub fn show_progress(&mut self) {
        // One attempt is enough when notifications are unavailable.
        self.started = None;
        if !self.enabled || env::var_os("FLIQ_TEST_SESSION").is_some() {
            return;
        }
        let cancel = self.cancel.clone();
        let shown = progress_data(self.done, self.total)
            .and_then(|data| progress_toast(&data, &self.text))
            .and_then(|item| {
                media::Dialog::with(item, move |action| {
                    if action == "cancel" {
                        cancel.store(true, Ordering::Relaxed);
                    }
                })
            });
        match shown {
            Ok(dialog) => self.progress = Some(dialog),
            Err(err) => log::report(&format!("Progress unavailable: {err}")),
        }
    }

    pub fn complete(&self) -> bool {
        self.done == self.total
    }

    pub fn record(&mut self, index: usize, task: &Task, result: Result<RunOutput>) {
        let result = result.map(|outcome| {
            self.remuxed += usize::from(outcome.remux);
            self.stills += outcome.stills;
            self.partial += outcome.partial;
            if let Some((before, after)) = outcome.sizes {
                self.sizes.0 += before;
                self.sizes.1 += after;
            }
            outcome.output
        });
        self.done += 1;
        match result {
            Err(e @ FliqError::Cancelled) => {
                self.cancelled += 1;
                log::report(&format!("✗ {}: {}", task.file.display(), e.report()));
            }
            Err(e) => {
                if let FliqError::MissingTool(name, url) = e.root() {
                    self.missing.insert((*name, *url));
                }
                self.failed += 1;
                if !self.codes.contains(&e.code()) {
                    self.codes.push(e.code());
                }
                log::report(&format!("✗ {}: {}", task.file.display(), e.report()));
            }
            Ok(out) if out == task.file => {
                self.skipped += 1;
                let reason = task.to.skip_reason(&self.text);
                let _ = writeln!(std::io::stdout(), "✓ {}: {reason}", out.display());
                if !self.reasons.contains(&reason) {
                    self.reasons.push(reason);
                }
            }
            Ok(out) => {
                if matches!(
                    task.to,
                    Operation::Action(Action::Combine | Action::MergePdf)
                ) {
                    self.combined += task.group.len().max(1);
                }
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
        // A slow selection of any size gets a progress bar. Video and audio
        // files show their own.
        let media = Format::from_name(&task.file).is_some_and(|f| f.is_video() || f.is_audio());
        if !media && !self.complete() && self.started.is_some_and(|t| t.elapsed() >= SLOW) {
            self.show_progress();
        }
        if self.progress.is_some()
            && (self.complete()
                || self
                    .last_update
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(150)))
        {
            if let Some(Err(e)) = self
                .progress
                .as_ref()
                .map(|p| p.update(self.done, self.total))
            {
                self.progress = None;
                log::report(&e.to_string());
            }
            self.last_update = Some(Instant::now());
        }
    }

    fn counts(&self, text: &Translator) -> String {
        let number = |key, count: usize| text.fill(key, &[("count", count.into())]);
        let succeeded = self.done - self.failed - self.cancelled - self.skipped;
        let mut count = succeeded;
        let mut format = String::new();
        let kind = match self.first.as_ref().map(|entry| entry.2) {
            _ if self.mixed => "processed",
            Some(Operation::Convert(to)) => {
                format = to.extension().to_ascii_uppercase();
                "format"
            }
            Some(Operation::Action(action)) => match action {
                Action::Compress
                | Action::FitSize
                | Action::CompressVideo
                | Action::FitVideo
                | Action::CompressPdf => "compressed",
                Action::Combine | Action::MergePdf => {
                    count = self.combined;
                    "combined"
                }
                Action::SplitPdf => "split",
                Action::ExtractPages => "pages",
                Action::Extract => "audio",
                Action::Profile => "converted",
                Action::Resize | Action::Aspect => "resized",
                Action::LockPdf => "locked",
                Action::UnlockPdf => "unlocked",
                Action::ExtractText => "text",
                // Opens a window and never reaches the queue.
                Action::Custom | Action::ResizeWindow => "processed",
                Action::Strip => "cleaned",
            },
            None => "processed",
        };
        let args = [("kind", kind.into()), ("format", format.into())];
        if self.failed + self.cancelled + self.skipped == 0 {
            let files = number("notify-files", count);
            return format!("{files} {}", text.fill("notify-work", &args));
        }
        let mut parts = Vec::new();
        if succeeded > 0 {
            let files = number("notify-files", count);
            parts.push(format!("{files} {}", text.fill("notify-part", &args)));
        }
        if self.failed > 0 {
            parts.push(number("notify-failed", self.failed));
        }
        if self.cancelled > 0 {
            parts.push(number("notify-cancelled", self.cancelled));
        }
        if self.skipped > 0 {
            let skipped = number("notify-skipped", self.skipped);
            parts.push(match self.reasons.as_slice() {
                [reason] => format!("{skipped} ({reason})"),
                _ => skipped,
            });
        }
        let mut message = parts.join(", ");
        // One shared reason fits here. The Operation center lists the rest.
        if let [code] = self.codes.as_slice() {
            message.push_str(&format!(". {} ({code})", code.title(text.locale())));
        }
        message
    }

    fn message(&self) -> String {
        self.message_in(&self.text)
    }

    fn message_in(&self, text: &Translator) -> String {
        let number = |key, count: usize| text.fill(key, &[("count", count.into())]);
        let mut message = self.counts(text);
        // Shown where the size is the point of the action.
        let resized = matches!(
            self.first,
            Some((
                ..,
                Operation::Action(
                    Action::Compress
                        | Action::FitSize
                        | Action::Resize
                        | Action::Profile
                        | Action::CompressVideo
                        | Action::FitVideo
                        | Action::CompressPdf
                        | Action::Aspect
                )
            ))
        );
        if resized && !self.mixed && self.sizes.1 > 0 {
            let size = |bytes| file_size(text.locale(), bytes);
            message.push_str(&format!(
                ". {} → {}",
                size(self.sizes.0),
                size(self.sizes.1)
            ));
        }
        if self.remuxed > 0 {
            let remuxed = number("notify-remuxed", self.remuxed);
            message.push_str(&format!(". {remuxed}"));
        }
        if self.stills > 0 {
            message.push_str(&format!(". {}", animation::note(self.stills, text)));
        }
        if self.partial > 0 {
            message.push_str(&format!(". {}", jpeg_end::note(self.partial, text)));
        }
        message
    }

    pub fn summarize(&mut self) {
        if !self.enabled {
            return;
        }
        let message = self.message();
        if env::var_os("FLIQ_TEST_SESSION").is_some() {
            for (name, url) in &self.missing {
                log::report(&format!("Install {name} from {url} and retry."));
            }
            log::report(&self.message_in(&Translator::default()));
            return;
        }
        for (name, url) in &self.missing {
            if let Err(e) = missing_tool_toast(name, url, &self.text).and_then(|item| {
                ToastNotificationManager::CreateToastNotifierWithId(&APP_ID.into())?.Show(&item)
            }) {
                log::report(&format!("Install {name} from {url}: {e}"));
            }
        }
        self.progress = None;
        if self.failed == self.done && !self.missing.is_empty() {
            return;
        }
        if let Err(e) = summary(
            &message,
            self.first.as_ref().map(|(_, path, _)| path.as_path()),
            self.failed + self.cancelled + self.stills + self.partial > 0 || self.reasons.len() > 1,
            &self.text,
        ) {
            let message = self.message_in(&Translator::default());
            log::report(&format!("{message} (toast failed: {e})"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(output: &str) -> RunOutput {
        RunOutput {
            output: output.into(),
            remux: false,
            source: None,
            stills: 0,
            partial: 0,
            sizes: None,
        }
    }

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
        let item = progress_toast(&data, &Translator::default())?;
        assert_eq!(item.Tag()?.to_string_lossy(), PROGRESS_TAG);
        let summary = action_toast(
            "50 files converted to PNG",
            &[
                ("notify-details", DETAILS_URI),
                ("notify-open", "fliq-open:example"),
            ],
            &Translator::default(),
        )?;
        let xml = summary.Content()?.GetXml()?.to_string_lossy();
        assert!(xml.contains("Open folder") && xml.contains("fliq-open:example"));
        assert!(xml.contains("Details") && xml.contains(DETAILS_URI));
        let progress = item.Content()?.GetXml()?.to_string_lossy();
        assert!(progress.contains("arguments=\"cancel\""), "{progress}");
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
            DETAILS_URI,
            "fliq-open:../test",
            "fliq-open:C:/file.png",
            "https://example.com",
        ] {
            assert!(resolve(dir.path(), bad).is_err());
        }
    }
    #[test]
    fn only_a_selection_of_pictures_is_timed() {
        let mut batch = Batch::new(2, false, "en");
        assert!(batch.progress_at().is_none());
        batch.pictures = true;
        assert!(batch.progress_at().is_some());
        batch.show_progress();
        assert!(batch.progress_at().is_none());
        let mut single = Batch::new(1, false, "en");
        single.pictures = true;
        assert!(single.progress_at().is_none());
    }

    #[test]
    fn remux_summary_marks_only_copied_streams() {
        let mut batch = Batch::new(2, true, "en");
        let task = Task {
            group: vec![],
            file: "clip.mkv".into(),
            to: Operation::Convert(crate::formats::Format::Mp4),
            opts: Default::default(),
        };
        batch.record(
            0,
            &task,
            Ok(RunOutput {
                remux: true,
                ..done("clip.mp4")
            }),
        );
        batch.record(1, &task, Ok(done("clip (1).mp4")));
        assert_eq!(
            batch.message(),
            "2 files converted to MP4. 1 remuxed (lossless)"
        );
    }
    #[test]
    fn summary_counts_and_first_input_order() {
        let mut batch = Batch::new(2, true, "en");
        let task = Task {
            group: vec![],
            file: "input.webp".into(),
            to: Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        batch.record(1, &task, Ok(done("second.png")));
        batch.record(0, &task, Ok(done("first.png")));
        assert!(batch.complete());
        assert_eq!(batch.first.as_ref().unwrap().1, PathBuf::from("first.png"));
        assert_eq!(batch.message(), "2 files converted to PNG");
        batch.failed = 1;
        assert_eq!(batch.message(), "1 file converted, 1 failed");
    }

    #[test]
    fn cancelled_files_are_not_counted_as_failed() {
        let mut batch = Batch::new(3, false, "tr");
        let task = Task {
            group: vec![],
            file: "input.webp".into(),
            to: Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        batch.record(0, &task, Ok(done("first.png")));
        batch.record(1, &task, Err(FliqError::Cancelled));
        assert_eq!(batch.message(), "1 dosya dönüştürüldü, 1 iptal edildi");
        batch.record(2, &task, Err(FliqError::EmptyFile));
        assert_eq!(
            batch.message_in(&Translator::new("en")),
            "1 file converted, 1 failed, 1 cancelled. The file is empty (FQ-203)"
        );
    }

    #[test]
    fn summary_names_a_code_only_when_every_failure_shares_it() {
        let mut batch = Batch::new(3, false, "en");
        let task = Task {
            group: vec![],
            file: "input.webp".into(),
            to: Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        batch.record(0, &task, Err(FliqError::EmptyFile));
        batch.record(1, &task, Err(FliqError::EmptyFile));
        assert_eq!(batch.message(), "2 failed. The file is empty (FQ-203)");
        batch.record(2, &task, Err(FliqError::SizeLimit));
        assert_eq!(batch.message(), "3 failed");
    }

    #[test]
    fn summary_reports_animations_that_became_still_images() {
        let mut batch = Batch::new(3, true, "en");
        let task = Task {
            group: vec![],
            file: "loop.gif".into(),
            to: Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        let still = |output| {
            Ok(RunOutput {
                stills: 1,
                ..done(output)
            })
        };
        batch.record(0, &task, Ok(done("photo.png")));
        assert_eq!(batch.message(), "1 file converted to PNG");
        batch.record(1, &task, still("loop.png"));
        assert_eq!(
            batch.message(),
            "2 files converted to PNG. 1 animated file kept only its first frame"
        );
        batch.record(2, &task, still("loop (1).png"));
        assert_eq!(
            batch.message(),
            "3 files converted to PNG. 2 animated files kept only their first frame"
        );
    }

    #[test]
    fn missing_tool_toasts_build_and_escape_xml() -> WinResult<()> {
        for (name, url) in [
            ("Pandoc", "https://pandoc.org/installing.html"),
            (
                "LibreOffice",
                "https://www.libreoffice.org/download/download-libreoffice/",
            ),
            (
                "HEIF Image Extensions (Microsoft Store)",
                "https://apps.microsoft.com/detail/9pmmsr1cgpwg",
            ),
        ] {
            let item = missing_tool_toast(name, url, &Translator::default())?;
            let xml = item.Content()?.GetXml()?.to_string_lossy();
            assert!(xml.contains(name), "{xml}");
            assert!(xml.contains("Download"), "{xml}");
            assert!(xml.contains(url), "{xml}");
        }
        assert_eq!(
            xml_escape(r#"A & B <C> "D" 'E'"#),
            "A &amp; B &lt;C&gt; &quot;D&quot; &apos;E&apos;"
        );
        let escaped = missing_tool_toast(
            r#"Tool & <Helper> "v1" 'x'"#,
            "https://example.com/?a=1&b=2",
            &Translator::default(),
        )?;
        let xml = escaped.Content()?.GetXml()?.to_string_lossy();
        assert!(xml.contains("Tool &amp; &lt;Helper"), "{xml}");
        assert!(xml.contains("https://example.com/?a=1&amp;b=2"), "{xml}");
        Ok(())
    }

    #[test]
    fn a_skipped_selection_says_why() {
        let task = |to| Task {
            group: vec![],
            file: "a.png".into(),
            to,
            opts: Default::default(),
        };
        let mut batch = Batch::new(3, false, "en");
        let png = task(Operation::Convert(Format::Png));
        batch.record(0, &png, Ok(done("a.png")));
        batch.record(1, &png, Ok(done("a.png")));
        assert_eq!(batch.message(), "2 skipped (already PNG)");
        batch.record(
            2,
            &task(Operation::Action(Action::Strip)),
            Ok(done("a.png")),
        );
        assert_eq!(batch.message(), "3 skipped");
    }

    #[test]
    fn combine_summary_counts_grouped_files() {
        let mut batch = Batch::new(1, true, "en");
        let task = Task {
            group: vec!["a.png".into(), "b.jpg".into(), "c.svg".into()],
            file: "a.png".into(),
            to: Operation::Action(Action::Combine),
            opts: Default::default(),
        };
        batch.record(0, &task, Ok(done("a.pdf")));
        assert!(batch.complete());
        assert_eq!(batch.message(), "3 files combined into PDF");
    }

    #[test]
    fn toasts_and_summaries_follow_the_language() -> WinResult<()> {
        let tr = Translator::new("tr");
        let xml = |item: ToastNotification| -> WinResult<String> {
            Ok(item.Content()?.GetXml()?.to_string_lossy())
        };
        let open = xml(action_toast(
            "a & b",
            &[("notify-open", "fliq-open:example")],
            &tr,
        )?)?;
        assert!(open.contains("Klasörü aç") && open.contains("a &amp; b"));
        let tool = xml(missing_tool_toast("Pandoc", "https://pandoc.org", &tr)?)?;
        assert!(tool.contains("Pandoc gerekli.") && tool.contains("İndir"));
        let progress = xml(progress_toast(&progress_data(0, 25)?, &tr)?)?;
        assert!(progress.contains("Dosyalar dönüştürülüyor") && progress.contains("{count}"));

        let task = |to| Task {
            group: vec![],
            file: "input.webp".into(),
            to,
            opts: Default::default(),
        };
        let png = task(Operation::Convert(crate::formats::Format::Png));
        let mut batch = Batch::new(3, false, "tr");
        batch.record(0, &png, Ok(done("a.png")));
        assert_eq!(batch.message(), "1 dosya PNG biçimine dönüştürüldü");
        batch.record(1, &png, Err(FliqError::EmptyFile));
        assert_eq!(
            batch.message(),
            "1 dosya dönüştürüldü, 1 başarısız. Dosya boş (FQ-203)"
        );
        batch.record(2, &png, Ok(done("input.webp")));
        assert_eq!(
            batch.message(),
            "1 dosya dönüştürüldü, 1 başarısız, 1 atlandı (zaten PNG). Dosya boş (FQ-203)"
        );

        let mut batch = Batch::new(1, false, "tr");
        let still = RunOutput {
            stills: 1,
            ..done("a.jpg")
        };
        batch.record(0, &task(Operation::Action(Action::Resize)), Ok(still));
        assert_eq!(
            batch.message(),
            "1 dosya boyutlandırıldı. 1 hareketli dosyanın yalnızca ilk karesi alındı"
        );
        Ok(())
    }

    #[test]
    fn summary_shows_sizes_only_when_they_are_the_point() {
        let message = |locale, to| {
            let mut batch = Batch::new(2, false, locale);
            let task = Task {
                group: vec![],
                file: "photo.jpg".into(),
                to,
                opts: Default::default(),
            };
            for (index, sizes) in [(8_000_000, 1_000_000), (400_000, 120_000)]
                .into_iter()
                .enumerate()
            {
                let output = RunOutput {
                    sizes: Some(sizes),
                    ..done("photo-compressed.jpg")
                };
                batch.record(index, &task, Ok(output));
            }
            batch.message()
        };
        let compress = Operation::Action(Action::Compress);
        assert_eq!(
            message("en", compress),
            "2 files compressed. 8.4 MB → 1.1 MB"
        );
        assert_eq!(
            message("tr", compress),
            "2 dosya sıkıştırıldı. 8,4 MB → 1,1 MB"
        );
        let png = Operation::Convert(Format::Png);
        assert_eq!(message("en", png), "2 files converted to PNG");
        for (bytes, expected) in [
            (1, "1 KB"),
            (999_000, "999 KB"),
            (999_001, "1 MB"),
            (24_960_000, "25 MB"),
            (999_950_000, "1 GB"),
            (2_540_000_000, "2.5 GB"),
        ] {
            assert_eq!(file_size("en", bytes), expected);
        }
    }
}
