use super::{notifier, progress_data, toast, xml_escape};
use crate::{
    error::{Code, FliqError, Result},
    i18n::Translator,
    log,
};
use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};
use windows::{
    core::{IInspectable, Interface, Result as WinResult, HSTRING},
    Foundation::TypedEventHandler,
    UI::Notifications::{
        NotificationUpdateResult, ToastActivatedEventArgs, ToastNotification, ToastNotifier,
    },
};

// Every dialog exists only while the owning job is alive. Hold the toast and
// callback until the decision arrives or the worker finishes.
pub(super) struct Dialog {
    item: ToastNotification,
    notifier: ToastNotifier,
    token: i64,
}

impl Dialog {
    fn show(item: ToastNotification) -> WinResult<(Self, Receiver<String>)> {
        let (tx, events) = mpsc::channel();
        let dialog = Self::with(item, move |action| {
            let _ = tx.send(action);
        })?;
        Ok((dialog, events))
    }

    pub(super) fn with(
        item: ToastNotification,
        chosen: impl Fn(String) + Send + Sync + 'static,
    ) -> WinResult<Self> {
        let notifier = notifier()?;
        let token = item.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_, arg| {
                if let Some(arg) = arg.as_ref() {
                    let action = arg.cast::<ToastActivatedEventArgs>()?.Arguments()?;
                    chosen(action.to_string_lossy());
                }
                Ok(())
            },
        ))?;
        notifier.Show(&item)?;
        Ok(Self {
            item,
            notifier,
            token,
        })
    }

    pub(super) fn update(&self, done: usize, total: usize) -> WinResult<()> {
        let data = progress_data(done, total)?;
        let result = self.notifier.UpdateWithTag(&data, &self.item.Tag()?)?;
        if result == NotificationUpdateResult::Succeeded {
            return Ok(());
        }
        Err(windows::core::Error::new(
            windows::core::HRESULT(0x80004005u32 as i32),
            "Progress notification unavailable",
        ))
    }
}
impl Drop for Dialog {
    fn drop(&mut self) {
        let _ = self.item.RemoveActivated(self.token);
        let _ = self.notifier.Hide(&self.item);
    }
}

fn request(question: &str, text: &Translator) -> WinResult<ToastNotification> {
    let question = xml_escape(question);
    let download = xml_escape(&text.text("notify-download"));
    let cancel = xml_escape(&text.text("notify-cancel"));
    toast(&format!(
        r#"<toast duration="long"><visual><binding template="ToastGeneric"><text>fliQ</text><text>{question}</text></binding></visual><actions><action content="{download}" arguments="download"/><action content="{cancel}" arguments="cancel"/></actions></toast>"#
    ))
}

pub(crate) fn download_consent(label: &str, text: &Translator) -> Result<bool> {
    let question = format!("{label}. {}", text.text("notify-ask"));
    let (_prompt, events) =
        request(&question, text)
            .and_then(Dialog::show)
            .map_err(|e| {
                FliqError::media(
            Code::ConsentNeeded,
            format!("Cannot ask for download permission ({e}). Install the tool from Optional tools in fliQ Settings."),
        )
            })?;
    Ok(events
        .recv_timeout(Duration::from_secs(90))
        .is_ok_and(|action| action == "download"))
}

pub(crate) struct MediaProgress {
    dialog: Option<(Dialog, Receiver<String>)>,
    percent: usize,
}

fn progress_item(name: &str, status: &str, text: &Translator) -> WinResult<ToastNotification> {
    static ID: AtomicU32 = AtomicU32::new(0);
    let name = xml_escape(name);
    let status = xml_escape(&text.text(status));
    let cancel = xml_escape(&text.text("notify-cancel"));
    let xml = format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>fliQ</text><text>{name}</text><progress status="{status}" value="{{fraction}}" valueStringOverride="{{count}}"/></binding></visual><actions><action content="{cancel}" arguments="cancel"/></actions><audio silent="true"/></toast>"#
    );
    let item = toast(&xml)?;
    item.SetTag(&HSTRING::from(format!(
        "media{:x}",
        ID.fetch_add(1, Ordering::Relaxed)
    )))?;
    item.SetData(&progress_data(0, 100)?)?;
    Ok(item)
}
impl MediaProgress {
    pub(crate) fn new(name: &str, enabled: bool) -> Self {
        Self::with(name, "notify-converting", enabled)
    }

    /// The first video or PDF from Explorer downloads its tool. Without this,
    /// nothing would happen on the screen until the download ends.
    pub(crate) fn download(id: &str, text: &Translator) -> Self {
        let name = text.text(&format!("tool-{id}-name"));
        Self::with(&name, "notify-downloading", true)
    }

    fn with(name: &str, status: &str, enabled: bool) -> Self {
        let dialog = if enabled {
            progress_item(name, status, &Translator::current())
                .and_then(Dialog::show)
                .map_err(|e| log::report(&format!("Progress unavailable: {e}")))
                .ok()
        } else {
            None
        };
        Self { dialog, percent: 0 }
    }
    pub(crate) fn cancelled(&self) -> bool {
        self.dialog
            .as_ref()
            .is_some_and(|(_, events)| events.try_iter().any(|event| event == "cancel"))
    }
    pub(crate) fn update(&mut self, percent: usize) {
        if percent <= self.percent {
            return;
        }
        self.percent = percent;
        // The user may have closed it. The conversion goes on.
        if let Some((dialog, _)) = &self.dialog {
            let _ = dialog.update(percent, 100);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "shows a real notification for a moment"]
    fn windows_shows_and_updates_the_download() {
        let mut shown = MediaProgress::download("ffmpeg", &Translator::new("tr"));
        let (dialog, _) = shown.dialog.as_ref().expect("notifications are on");
        std::thread::sleep(Duration::from_secs(1));
        dialog.update(40, 100).unwrap();
        shown.update(80);
        assert!(!shown.cancelled());
        std::thread::sleep(Duration::from_secs(2));
    }
    #[test]
    fn buttons_and_escaped_filename() -> WinResult<()> {
        for (locale, download, cancel) in [("en", "Download", "Cancel"), ("tr", "İndir", "İptal")]
        {
            let text = Translator::new(locale);
            let prompt = request("Ready?", &text)?.Content()?.GetXml()?;
            let prompt = prompt.to_string_lossy();
            // The answer is read from the argument, so it stays the same.
            assert!(prompt.contains(download) && prompt.contains("arguments=\"download\""));
            let item = progress_item("A & B.mp4", "notify-downloading", &text)?;
            let xml = item.Content()?.GetXml()?.to_string_lossy();
            assert!(xml.contains(cancel) && xml.contains("A &amp; B"));
            assert!(xml.contains(&text.text("notify-downloading")));
        }
        Ok(())
    }
}
