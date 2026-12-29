#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod custom;

use fliq::{
    config::{Config, Theme},
    formats::Format,
    i18n::{normalize_locale, Translator},
    shell::{self, Menu},
    usage::{self, Usage},
};
use serde::Serialize;
use std::collections::BTreeMap;
#[cfg(test)]
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
struct SettingsState {
    config: Config,
    defaults: BTreeMap<String, Menu>,
    usage: BTreeMap<String, BTreeMap<String, u64>>,
    strings: BTreeMap<String, String>,
    platform: &'static str,
    /// What saving did to the Explorer menu: updated, unchanged, none or failed.
    menu: &'static str,
}

#[derive(Debug, Clone, Serialize)]
struct RegisterResult {
    registered: usize,
    message: String,
}

fn current_platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "other"
    }
}

/// Clamp user-supplied settings to valid engine bounds and drop default-matching
/// per-extension format overrides so config.toml stays minimal and canonical.
fn sanitize_config(mut config: Config, defaults: &BTreeMap<String, Menu>) -> Config {
    if fliq::convert::exact::parse_color(&config.jpeg_background).is_err() {
        config.jpeg_background = "#ffffff".into();
    }
    config.jpeg_quality = config.jpeg_quality.clamp(1, 100);
    config.webp_quality = config.webp_quality.min(100);
    config.compress_jpeg_quality = config.compress_jpeg_quality.clamp(1, 100);
    config.resize = config
        .resize
        .parse::<fliq::convert::size::Resize>()
        .unwrap_or_default()
        .to_string();
    config.video_target_kb = config.video_target_kb.clamp(1, 10_000_000);
    config.target_kb = config.target_kb.clamp(1, 1_000_000);
    config.language = normalize_locale(&config.language).to_owned();

    let mut clean_formats = BTreeMap::new();
    for (ext, requested) in config.formats {
        let key = ext.trim().trim_start_matches('.').to_ascii_lowercase();
        let Some(default_entry) = defaults.get(&key) else {
            continue;
        };
        let mut enabled = Vec::new();
        for target in requested {
            let Some(fmt) = Format::from_extension_str(&target) else {
                continue;
            };
            if default_entry.targets.contains(&fmt) {
                let canonical = fmt.extension().to_owned();
                if !enabled.contains(&canonical) {
                    enabled.push(canonical);
                }
            }
        }
        let default_names: Vec<String> = default_entry
            .targets
            .iter()
            .map(|f| f.extension().to_owned())
            .collect();
        if enabled != default_names {
            clean_formats.insert(key, enabled);
        }
    }
    config.formats = clean_formats;
    let mut hidden = Vec::new();
    for action in config.hidden_actions {
        if !hidden.contains(&action) {
            hidden.push(action);
        }
    }
    config.hidden_actions = hidden;
    config
}

fn build_state(config: Config, usage: Usage) -> Result<SettingsState, String> {
    let defaults = shell::default_menu().map_err(|e| e.to_string())?;
    let config = sanitize_config(config, &defaults);
    let translator = Translator::new(&config.language);
    Ok(SettingsState {
        strings: translator.ui_strings(),
        config,
        defaults,
        usage: usage.counts,
        platform: current_platform(),
        menu: "unchanged",
    })
}

#[cfg(test)]
fn build_state_from(config_path: &Path, usage_path: &Path) -> Result<SettingsState, String> {
    let config = Config::load_from(config_path, |_| {});
    let usage = Usage::load_from(usage_path);
    build_state(config, usage)
}

#[cfg(test)]
fn save_config_to(
    config: Config,
    config_path: &Path,
    usage_path: &Path,
) -> Result<SettingsState, String> {
    let defaults = shell::default_menu().map_err(|e| e.to_string())?;
    let config = sanitize_config(config, &defaults);
    config.save_to(config_path).map_err(|e| e.to_string())?;
    let usage = Usage::load_from(usage_path);
    build_state(config, usage)
}

#[cfg(test)]
fn clear_usage_at(config_path: &Path, usage_path: &Path) -> Result<SettingsState, String> {
    usage::clear_at(usage_path).map_err(|e| e.to_string())?;
    build_state_from(config_path, usage_path)
}

#[tauri::command]
fn get_state() -> Result<SettingsState, String> {
    build_state(Config::load(), Usage::load())
}

/// Saved settings take effect in Explorer without a second step. A user who
/// never installed the menu does not get one by saving.
fn update_menu(previous: &Config, config: &Config) -> &'static str {
    if !shell::registered() {
        return "none";
    }
    if config.same_menu(previous) {
        return "unchanged";
    }
    match shell::register() {
        Ok(_) => "updated",
        Err(_) => "failed",
    }
}

#[tauri::command]
fn save_config(config: Config) -> Result<SettingsState, String> {
    let defaults = shell::default_menu().map_err(|e| e.to_string())?;
    let config = sanitize_config(config, &defaults);
    let previous = Config::load();
    config.save().map_err(|e| e.to_string())?;
    let menu = update_menu(&previous, &config);
    let mut state = build_state(config, Usage::load())?;
    state.menu = menu;
    Ok(state)
}

#[tauri::command]
fn reregister_menu() -> Result<RegisterResult, String> {
    let config = Config::load();
    shell::registration_program().map_err(|e| e.message(&config.language))?;
    let registered = shell::register().map_err(|e| e.message(&config.language))?;
    let translator = Translator::new(&config.language);
    Ok(RegisterResult {
        registered,
        message: format!("{} ({registered})", translator.text("ui-reregistered")),
    })
}

#[tauri::command]
fn preview_language(language: String) -> BTreeMap<String, String> {
    Translator::new(&language).ui_strings()
}

fn window_theme(theme: Theme) -> Option<tauri::Theme> {
    match theme {
        Theme::Dark => Some(tauri::Theme::Dark),
        Theme::Light => Some(tauri::Theme::Light),
        Theme::System => None,
    }
}

#[tauri::command]
fn preview_theme(window: tauri::WebviewWindow, theme: Theme) -> Result<(), String> {
    window
        .set_theme(window_theme(theme))
        .map_err(|e| e.to_string())
}

/// What the page shows first. Sending it along saves the page from asking and
/// from showing another language until the answer is there.
fn first_state(config: Config) -> String {
    const LARGEST: usize = 512 * 1024;
    let Ok(state) = build_state(config, Usage::load()) else {
        return String::new();
    };
    #[cfg(windows)]
    let batches = fliq::activity::list().ok();
    #[cfg(not(windows))]
    let batches: Option<serde_json::Value> = None;
    let script = |batches| {
        let first = serde_json::json!({ "state": state, "batches": batches });
        format!("window.__FLIQ_FIRST__ = {first};")
    };
    let whole = script(batches);
    if whole.len() <= LARGEST {
        whole
    } else {
        script(None)
    }
}

#[tauri::command]
fn clear_usage() -> Result<(), String> {
    usage::clear().map_err(|e| e.to_string())
}

#[cfg(windows)]
#[tauri::command]
fn dependency_progress() -> Option<fliq::DependencyProgress> {
    fliq::dependency_progress()
}

#[cfg(windows)]
#[tauri::command]
async fn dependency_status() -> Result<[fliq::DependencyStatus; 2], String> {
    tauri::async_runtime::spawn_blocking(fliq::dependency_status)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
#[tauri::command]
async fn install_dependency(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || fliq::install_dependency(&id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
async fn settings_work<T: Send + 'static, E: std::fmt::Display + Send + 'static>(
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(windows)]
#[tauri::command]
async fn activity_list() -> Result<serde_json::Value, String> {
    settings_work(fliq::activity::list).await
}

#[cfg(windows)]
#[tauri::command]
async fn activity_clear() -> Result<(), String> {
    settings_work(fliq::activity::clear).await
}

#[cfg(windows)]
#[tauri::command]
async fn activity_undo(batch_id: String, entry_id: String) -> Result<(), String> {
    settings_work(move || fliq::activity::undo(&batch_id, &entry_id)).await
}

#[cfg(windows)]
#[tauri::command]
async fn activity_show(batch_id: String, entry_id: String, output: bool) -> Result<(), String> {
    settings_work(move || fliq::activity::show(&batch_id, &entry_id, output)).await
}

#[cfg(windows)]
#[tauri::command]
async fn activity_retry(batch_id: String) -> Result<(), String> {
    settings_work(move || fliq::activity::retry(&batch_id)).await
}

#[cfg(windows)]
#[tauri::command]
async fn error_page(language: String, code: String) -> Result<(), String> {
    settings_work(move || fliq::updates::error_page(&language, &code)).await
}

#[cfg(windows)]
#[tauri::command]
async fn update_state() -> Result<fliq::updates::State, String> {
    settings_work(fliq::updates::state).await
}

#[cfg(windows)]
#[tauri::command]
async fn update_auto(enabled: bool) -> Result<fliq::updates::State, String> {
    settings_work(move || fliq::updates::automatic(enabled)).await
}

#[cfg(windows)]
#[tauri::command]
async fn update_check(automatic: bool) -> Result<Option<String>, String> {
    settings_work(move || fliq::updates::check(automatic)).await
}

#[cfg(windows)]
#[tauri::command]
async fn update_install(version: String) -> Result<(), String> {
    settings_work(move || fliq::updates::install(&version)).await
}

#[cfg(windows)]
#[tauri::command]
async fn update_release() -> Result<(), String> {
    settings_work(fliq::updates::release_page).await
}

#[cfg(windows)]
#[tauri::command]
async fn report_details() -> Result<fliq::feedback::Details, String> {
    settings_work(|| Ok::<_, String>(fliq::feedback::details())).await
}

#[cfg(windows)]
#[tauri::command]
async fn report_open() -> Result<(), String> {
    settings_work(fliq::feedback::open).await
}

fn main() {
    #[cfg(windows)]
    let asks = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--custom");
    #[cfg(not(windows))]
    let asks = false;
    #[cfg(windows)]
    let Some(mut only) = fliq::settings_window::Only::claim(if asks {
        fliq::settings_window::CUSTOM
    } else {
        fliq::settings_window::SETTINGS
    }) else {
        return;
    };
    #[cfg(windows)]
    let selection = custom::Selection::default();
    #[cfg(windows)]
    if asks && !selection.refresh() {
        return;
    }
    if let Err(err) = tauri::Builder::default()
        .setup(move |app| {
            let config = Config::load();
            let theme = window_theme(config.theme);
            #[cfg(windows)]
            let dark = fliq::waiting::dark(config.theme);
            #[cfg(not(windows))]
            let dark = config.theme == Theme::Dark;
            let words = Translator::new(&config.language);
            // Longer than a usual start, which would only flash the text.
            #[cfg(windows)]
            fliq::waiting::start(
                words.text("ui-waiting"),
                dark,
                std::time::Duration::from_millis(700),
            );
            let mut shape = app.config().app.windows[0].clone();
            if asks {
                shape.url = tauri::WebviewUrl::App("custom.html".into());
                #[cfg(windows)]
                {
                    (shape.width, shape.height) = selection.window_size();
                }
                (shape.min_width, shape.min_height) = (Some(620.0), Some(430.0));
            }
            let title = if asks { "ui-custom-title" } else { "ui-title" };
            #[cfg(windows)]
            let first = if asks {
                selection.first_state(&config)
            } else {
                first_state(config)
            };
            #[cfg(not(windows))]
            let first = first_state(config);
            let mut window = tauri::WebviewWindowBuilder::from_config(app, &shape)?
                .title(words.text(title))
                .theme(theme)
                .initialization_script(first)
                // Starting the graphics process delays the first picture by about
                // 200 ms, and this page draws as smoothly without it. The features
                // are the ones that Tauri turns off by default.
                .additional_browser_args(
                    "--disable-gpu --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
                )
                // The page changes its title with the language; the title bar follows.
                .on_document_title_changed(|window, title| {
                    let _ = window.set_title(&title);
                });
            // Without this the window is white until the page is drawn.
            window = window.background_color(if dark {
                (0x1e, 0x1e, 0x1e).into()
            } else {
                (0xff, 0xff, 0xff).into()
            });
            #[cfg(windows)]
            {
                window = window.on_page_load(|_, load| {
                    if load.event() == tauri::webview::PageLoadEvent::Finished {
                        fliq::waiting::finish();
                    }
                });
            }
            let _window = window.build()?;
            #[cfg(windows)]
            {
                use tauri::Manager;
                only.opened(_window.hwnd()?.0 as isize);
                app.manage(std::sync::Mutex::new(only));
                if asks {
                    let _ = fliq::custom::opened();
                }
                app.manage(selection);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            preview_language,
            preview_theme,
            save_config,
            reregister_menu,
            clear_usage,
            #[cfg(windows)]
            dependency_status,
            #[cfg(windows)]
            dependency_progress,
            #[cfg(windows)]
            install_dependency,
            #[cfg(windows)]
            activity_list,
            #[cfg(windows)]
            activity_clear,
            #[cfg(windows)]
            activity_undo,
            #[cfg(windows)]
            activity_show,
            #[cfg(windows)]
            activity_retry,
            #[cfg(windows)]
            error_page,
            #[cfg(windows)]
            update_state,
            #[cfg(windows)]
            update_auto,
            #[cfg(windows)]
            update_check,
            #[cfg(windows)]
            update_install,
            #[cfg(windows)]
            update_release,
            #[cfg(windows)]
            report_details,
            #[cfg(windows)]
            report_open,
            #[cfg(windows)]
            custom::custom_files,
            #[cfg(windows)]
            custom::custom_preview,
            #[cfg(windows)]
            custom::custom_details,
            #[cfg(windows)]
            custom::custom_trial,
            #[cfg(windows)]
            custom::custom_color,
            #[cfg(windows)]
            custom::custom_order,
            #[cfg(windows)]
            custom::custom_thumb,
            #[cfg(windows)]
            custom::custom_pages,
            #[cfg(windows)]
            custom::custom_start,
            #[cfg(windows)]
            custom::custom_close
        ])
        .run(tauri::generate_context!())
    {
        eprintln!("fliq-settings failed: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fliq::convert::Action;

    #[test]
    fn preview_uses_fluent_without_saving_a_config() {
        assert_eq!(
            preview_language("tr-TR".into())["ui-title"],
            "fliQ Ayarları"
        );
        assert_eq!(preview_language("en".into())["ui-title"], "fliQ Settings");
    }

    #[test]
    fn sanitize_clamps_values_normalizes_language_and_drops_defaults() {
        let defaults = shell::default_menu().unwrap();
        let mut formats = BTreeMap::new();
        // Matches default webp order -> should be omitted.
        formats.insert(
            "webp".into(),
            ["png", "jpg", "gif", "ico", "pdf"].map(Into::into).to_vec(),
        );
        // Custom reordered subset with alias + unknown + duplicate -> normalized.
        formats.insert(
            ".PNG".into(),
            vec![
                "ico".into(),
                "jpeg".into(),
                "ico".into(),
                "bogus".into(),
                "mp4".into(),
            ],
        );
        formats.insert("unknown".into(), vec!["png".into()]);

        let dirty = Config {
            jpeg_quality: 0,
            jpeg_background: "invalid".into(),
            webp_quality: 150,
            webp_lossless: true,
            resize: "0%".into(),
            video_quality: Default::default(),
            profiles: vec![],
            active_profile: None,
            video_target_kb: 25000,
            pdf_pages: "1".to_owned(),
            target_kb: 0,
            compress_jpeg_quality: 255,
            max_threads: 4,
            performance_mode: Default::default(),
            notifications: false,
            language: "tr-TR".into(),
            theme: Default::default(),
            adaptive_ordering: false,
            hidden_actions: vec![Action::Strip, Action::Combine, Action::Strip],
            formats,
        };

        let clean = sanitize_config(dirty, &defaults);
        assert_eq!(clean.jpeg_quality, 1);
        assert_eq!(clean.jpeg_background, "#ffffff");
        assert_eq!(clean.webp_quality, 100);
        assert_eq!(clean.resize, "1920x1080");
        assert_eq!(clean.target_kb, 1);
        assert_eq!(clean.compress_jpeg_quality, 100);
        assert_eq!(clean.language, "tr");
        assert_eq!(clean.hidden_actions, [Action::Strip, Action::Combine]);
        assert!(!clean.formats.contains_key("webp"));
        assert!(!clean.formats.contains_key("unknown"));
        assert_eq!(clean.formats["png"], vec!["ico", "jpg"]);
    }

    #[test]
    fn save_config_and_clear_usage_roundtrip_with_fluent_strings() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("config.toml");
        let usage_path = dir.path().join("usage.json");

        usage::record_at(&usage_path, Format::Webp, Format::Jpeg).unwrap();
        let initial = build_state_from(&cfg_path, &usage_path).unwrap();
        assert_eq!(initial.config.language, "en");
        assert_eq!(initial.strings["ui-title"], "fliQ Settings");
        assert_eq!(initial.usage["webp"]["jpg"], 1);
        assert!(initial.defaults.contains_key("webp"));

        let mut updated = initial.config.clone();
        updated.language = "tr".into();
        updated.jpeg_quality = 77;
        updated.notifications = false;
        updated.adaptive_ordering = false;
        updated
            .formats
            .insert("webp".into(), vec!["ico".into(), "png".into()]);

        let saved = save_config_to(updated, &cfg_path, &usage_path).unwrap();
        assert_eq!(saved.config.language, "tr");
        assert_eq!(saved.config.jpeg_quality, 77);
        assert!(!saved.config.notifications);
        assert!(!saved.config.adaptive_ordering);
        assert_eq!(saved.config.formats["webp"], vec!["ico", "png"]);
        assert_eq!(saved.strings["ui-title"], "fliQ Ayarları");
        assert_eq!(saved.strings["ui-reregister"], "Menüyü güncelle");

        let cleared = clear_usage_at(&cfg_path, &usage_path).unwrap();
        assert!(cleared.usage.is_empty());
        assert_eq!(cleared.config.jpeg_quality, 77);
    }
}
