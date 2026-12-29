//! The window behind "Custom" in the right-click menu.
use fliq::{
    config::Config,
    custom::{self, Choice},
    i18n::Translator,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

/// Explorer starts one process per file, so files that arrive this soon after
/// each other were selected together. Later ones are a new selection.
const TOGETHER: u64 = 2_500;

#[derive(Default)]
struct Files {
    at: u64,
    paths: Vec<PathBuf>,
    /// Counts selections, so that the page notices a change.
    version: u32,
    /// The section that the menu asked for, and how many clicks there were. The
    /// page follows a new click and leaves the user alone otherwise.
    section: Option<String>,
    clicks: u32,
}

impl Files {
    fn add(&mut self, added: Vec<custom::Added>) {
        for batch in added {
            if batch.at.saturating_sub(self.at) > TOGETHER {
                self.paths.clear();
                self.section = batch.section;
                self.clicks += 1;
            }
            self.at = self.at.max(batch.at);
            for path in batch.files {
                if !self.paths.contains(&path) {
                    self.paths.push(path);
                }
            }
            self.version += 1;
        }
    }
}

#[derive(Serialize)]
pub struct Shown {
    version: u32,
    names: Vec<String>,
    count: usize,
    sections: Vec<&'static str>,
    section: Option<String>,
    clicks: u32,
    /// Pictures alone can keep their resolution.
    videos: bool,
}

#[derive(Default)]
pub struct Selection(Mutex<Files>);

impl Selection {
    fn files(&self) -> MutexGuard<'_, Files> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Take what the menu has added, and tell whether there is anything.
    pub fn refresh(&self) -> bool {
        let mut files = self.files();
        files.add(custom::take().unwrap_or_default());
        !files.paths.is_empty()
    }

    fn shown(&self) -> Shown {
        let files = self.files();
        Shown {
            version: files.version,
            names: files
                .paths
                .iter()
                .take(3)
                .map(|path| {
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into()
                })
                .collect(),
            count: files.paths.len(),
            sections: custom::sections(&files.paths),
            section: files.section.clone(),
            clicks: files.clicks,
            videos: files
                .paths
                .iter()
                .any(|path| custom::sections(std::slice::from_ref(path)).contains(&"fit-video")),
        }
    }

    /// The formats need more room than the single fields of a PDF.
    pub fn window_size(&self) -> (f64, f64) {
        let sections = self.shown().sections;
        if sections.contains(&"aspect") {
            (820.0, 700.0)
        } else if sections
            .iter()
            .any(|name| matches!(*name, "combine" | "merge"))
        {
            (680.0, 600.0)
        } else {
            (680.0, 440.0)
        }
    }

    pub fn first_state(&self, config: &Config) -> String {
        let strings: BTreeMap<_, _> = Translator::new(&config.language)
            .ui_strings()
            .into_iter()
            .filter(|(key, _)| key.starts_with("ui-custom-"))
            .collect();
        let first = serde_json::json!({
            "strings": strings,
            "language": config.language,
            "files": self.shown(),
            "target_kb": config.target_kb,
            "video_target_kb": config.video_target_kb,
            "pages": config.pdf_pages,
        });
        format!("window.__FLIQ_CUSTOM__ = {first};")
    }
}

/// The selection, when it changed since `version`.
#[tauri::command]
pub fn custom_files(selection: tauri::State<'_, Selection>, version: u32) -> Option<Shown> {
    selection.refresh();
    Some(selection.shown()).filter(|shown| shown.version != version)
}

/// The thumbnail of the first file.
#[tauri::command]
pub async fn custom_preview(
    selection: tauri::State<'_, Selection>,
) -> Result<tauri::ipc::Response, String> {
    let path = selection.files().paths.first().cloned();
    let path = path.ok_or_else(String::new)?;
    crate::settings_work(move || custom::preview(&path))
        .await
        .map(tauri::ipc::Response::new)
}

/// The size of the first file.
#[tauri::command]
pub async fn custom_details(
    selection: tauri::State<'_, Selection>,
) -> Result<custom::Details, String> {
    let path = selection.files().paths.first().cloned();
    let path = path.ok_or_else(String::new)?;
    crate::settings_work(move || custom::details(&path)).await
}

/// The general color of the first file.
#[tauri::command]
pub async fn custom_color(selection: tauri::State<'_, Selection>) -> Result<String, String> {
    let path = selection.files().paths.first().cloned();
    let path = path.ok_or_else(String::new)?;
    crate::settings_work(move || custom::color(&path)).await
}

/// What the choice would make of the first file. Nothing is written.
#[tauri::command]
pub async fn custom_trial(
    selection: tauri::State<'_, Selection>,
    choice: Choice,
) -> Result<Option<custom::Details>, String> {
    let path = selection.files().paths.first().cloned();
    let path = path.ok_or_else(String::new)?;
    crate::settings_work(move || {
        custom::trial(&path, &choice).map_err(|e| e.message(&Config::load().language))
    })
    .await
}

/// The files as they would be joined without any change.
#[tauri::command]
pub fn custom_order(selection: tauri::State<'_, Selection>) -> Vec<custom::Listed> {
    custom::listed(&selection.files().paths)
}

/// A small picture of the file with this number.
#[tauri::command]
pub async fn custom_thumb(
    selection: tauri::State<'_, Selection>,
    index: usize,
) -> Result<tauri::ipc::Response, String> {
    let path = selection.files().paths.get(index).cloned();
    let path = path.ok_or_else(String::new)?;
    crate::settings_work(move || custom::thumb(&path))
        .await
        .map(tauri::ipc::Response::new)
}

/// How many pages the file with this number adds.
#[tauri::command]
pub async fn custom_pages(
    selection: tauri::State<'_, Selection>,
    index: usize,
) -> Result<usize, String> {
    let path = selection.files().paths.get(index).cloned();
    let path = path.ok_or_else(String::new)?;
    crate::settings_work(move || custom::pages(&path)).await
}

/// The order that the page shows, and the selection that it belongs to.
#[derive(Deserialize)]
pub struct Order {
    version: u32,
    files: Vec<usize>,
}

impl Files {
    /// The files for the job, or `None` when the order is out of date.
    fn chosen(&self, choice: &Choice, order: Option<&Order>) -> Option<Vec<PathBuf>> {
        if !choice.joins() {
            return Some(self.paths.clone());
        }
        let order = order.filter(|order| order.version == self.version)?;
        custom::arranged(&self.paths, &order.files)
    }
}

/// `invalid` asks the user to correct a value, `changed` to look at the order
/// again. Other errors are shown as text.
#[tauri::command]
pub async fn custom_start(
    window: tauri::WebviewWindow,
    selection: tauri::State<'_, Selection>,
    choice: Choice,
    order: Option<Order>,
) -> Result<(), String> {
    if !choice.valid() {
        return Err("invalid".into());
    }
    if choice.joins() {
        // A file that arrived since the page last asked changes the order.
        selection.refresh();
    }
    let paths = selection.files().chosen(&choice, order.as_ref());
    let paths = paths.ok_or("changed")?;
    let done = tauri::async_runtime::spawn_blocking(move || custom::run(&paths, &choice));
    done.await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.message(&Config::load().language))?;
    custom_close(window);
    Ok(())
}

#[tauri::command]
pub fn custom_close(window: tauri::WebviewWindow) {
    let _ = window.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_that_joins_files_needs_the_order_of_this_selection() {
        let files = Files {
            paths: ["a.pdf", "b.pdf"].map(PathBuf::from).to_vec(),
            version: 3,
            ..Default::default()
        };
        let order = |version| Order {
            version,
            files: vec![1, 0],
        };
        let chosen = files.chosen(&Choice::MergePdf, Some(&order(3)));
        assert_eq!(chosen.unwrap(), ["b.pdf", "a.pdf"].map(PathBuf::from));
        assert!(files.chosen(&Choice::MergePdf, Some(&order(2))).is_none());
        assert!(files.chosen(&Choice::MergePdf, None).is_none());
        assert!(files.chosen(&Choice::CompressPdf, None).is_some());
    }

    #[test]
    fn files_of_one_click_join_and_a_later_click_replaces_them() {
        let batch = |at, name: &str| custom::Added {
            at,
            files: vec![name.into()],
            section: (at < 15_000).then(|| "resize".into()),
        };
        let mut files = Files::default();
        files.add(vec![batch(10_000, "a.jpg"), batch(10_200, "b.jpg")]);
        files.add(vec![batch(12_000, "c.jpg"), batch(12_001, "a.jpg")]);
        assert_eq!(files.paths, ["a.jpg", "b.jpg", "c.jpg"].map(PathBuf::from));
        assert_eq!(
            (files.section.as_deref(), files.clicks),
            (Some("resize"), 1)
        );
        files.add(vec![batch(20_000, "d.pdf")]);
        assert_eq!(files.paths, ["d.pdf"].map(PathBuf::from));
        assert_eq!((files.section.as_deref(), files.clicks), (None, 2));
    }
}
