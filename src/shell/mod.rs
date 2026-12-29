//! Context menu generation for Explorer, Finder and Linux file managers.

pub mod linux;
pub mod macos;
#[cfg(windows)]
pub(crate) mod registry;

use crate::{
    config::Config,
    convert::{Action, Operation},
    error::{FliqError, Result},
    formats::Format,
    i18n::Translator,
    usage::Usage,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const EMBEDDED: &str = include_str!("../../assets/formats.json");

#[derive(Deserialize)]
struct ConversionMap {
    version: u32,
    map: BTreeMap<String, Menu>,
    aliases: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Menu {
    pub targets: Vec<Format>,
    pub actions: Vec<Action>,
}

type Aliases = BTreeMap<String, String>;

pub(crate) fn resizable(source: Format) -> bool {
    matches!(
        source,
        Format::Jpeg | Format::Webp | Format::Png | Format::Heic | Format::Avif
    )
}

/// Whether the Explorer menu of an extension offers the image profiles.
fn shows_profiles(ext: &str, config: &Config) -> bool {
    Format::from_extension_str(ext).is_some_and(resizable)
        && !config.hidden_actions.contains(&Action::Profile)
}

/// Validate the embedded map, returning canonical entries and their aliases.
fn parse(json: &str) -> Result<(BTreeMap<String, Menu>, Aliases)> {
    let spec: ConversionMap = serde_json::from_str(json)?;
    if spec.version != 2 || spec.map.is_empty() {
        return Err(FliqError::InvalidMap(
            "expected a nonempty version 2 map".into(),
        ));
    }
    let menu = spec.map;
    for (ext, entry) in &menu {
        let source = Format::from_extension_str(ext)
            .filter(|f| f.extension() == ext)
            .ok_or_else(|| FliqError::InvalidMap(format!("invalid source {ext}")))?;
        if entry.targets.is_empty()
            || entry.targets.contains(&source)
            || entry
                .targets
                .iter()
                .enumerate()
                .any(|(i, target)| entry.targets[..i].contains(target))
        {
            return Err(FliqError::InvalidMap(format!("invalid targets for {ext}")));
        }
        if entry.actions.iter().any(|action| match action {
            // Requires a dynamic ID, or options that only the window asks for.
            Action::Profile | Action::Aspect | Action::LockPdf | Action::UnlockPdf => true,
            Action::ExtractText => !source.is_picture() && source != Format::Pdf,
            Action::Custom => false,
            Action::Combine => !source.is_picture(),
            Action::Extract | Action::CompressVideo | Action::FitVideo => !source.is_video(),
            Action::MergePdf | Action::SplitPdf | Action::ExtractPages | Action::CompressPdf => {
                source != Format::Pdf
            }
            Action::Compress | Action::Strip => {
                !matches!(source, Format::Jpeg | Format::Webp | Format::Png)
            }
            Action::Resize | Action::ResizeWindow | Action::FitSize => !resizable(source),
        }) || entry
            .actions
            .iter()
            .enumerate()
            .any(|(i, action)| entry.actions[..i].contains(action))
        {
            return Err(FliqError::InvalidMap(format!("invalid actions for {ext}")));
        }
    }
    for (alias, source) in &spec.aliases {
        if alias.is_empty()
            || !alias
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            || menu.contains_key(alias)
            || !menu.contains_key(source)
            || Format::from_extension_str(alias) != Format::from_extension_str(source)
        {
            return Err(FliqError::InvalidMap(format!(
                "invalid alias {alias} for {source}"
            )));
        }
    }
    Ok((menu, spec.aliases))
}

fn with_aliases(mut menu: BTreeMap<String, Menu>, aliases: &Aliases) -> BTreeMap<String, Menu> {
    for (alias, source) in aliases {
        if let Some(entry) = menu.get(source).cloned() {
            menu.insert(alias.clone(), entry);
        }
    }
    menu
}

fn load(json: &str) -> Result<BTreeMap<String, Menu>> {
    let (menu, aliases) = parse(json)?;
    Ok(with_aliases(menu, &aliases))
}

/// The shipped menu for canonical extensions only (no `jpeg`, `tif`, ...).
pub fn default_menu() -> Result<BTreeMap<String, Menu>> {
    parse(EMBEDDED).map(|(menu, _)| menu)
}

/// The shipped menu with every alias extension resolved to its source entry.
pub fn default_menu_with_aliases() -> Result<BTreeMap<String, Menu>> {
    load(EMBEDDED)
}

/// The menu after the user's enabled targets, hidden actions and local adaptive
/// ordering.
pub fn effective_menu(config: &Config, usage: &Usage) -> Result<BTreeMap<String, Menu>> {
    let (mut menu, aliases) = parse(EMBEDDED)?;
    for (ext, entry) in &mut menu {
        if let Some(enabled) = config.formats.get(ext) {
            let mut targets = Vec::new();
            for target in enabled.iter().filter_map(|t| Format::from_extension_str(t)) {
                if entry.targets.contains(&target) && !targets.contains(&target) {
                    targets.push(target);
                }
            }
            entry.targets = targets;
        }
        entry
            .actions
            .retain(|action| !config.hidden_actions.contains(action));
        // The classic Explorer menu shows 16 entries at most. "Combine into PDF"
        // does the same for one picture, and the window behind "Custom" covers
        // the others, so rather those than hide a profile.
        if cfg!(windows) && shows_profiles(ext, config) {
            let profiles = crate::profiles::all(&config.profiles).count();
            let full = |entry: &Menu| entry.targets.len() + entry.actions.len() + profiles > 16;
            if full(entry) {
                entry.targets.retain(|target| *target != Format::Pdf);
            }
            for spare in [Action::FitSize, Action::Resize, Action::ExtractText] {
                let window = [Action::Custom, Action::ResizeWindow];
                if full(entry) && entry.actions.iter().any(|a| window.contains(a)) {
                    entry.actions.retain(|action| *action != spare);
                }
            }
        }
        usage.reorder_targets(ext, &mut entry.targets, config.adaptive_ordering);
    }
    Ok(with_aliases(menu, &aliases))
}

type Menus = BTreeMap<String, Menu>;

/// Compare effective orders, including aliases, disabled targets and tie order.
/// The caller holds usage.lock through publication and menu refresh.
pub(crate) fn refresh_adaptive(before: &Usage, after: &Usage) -> Result<()> {
    let config = Config::load();
    if !config.adaptive_ordering {
        return Ok(());
    }
    let old = effective_menu(&config, before)?;
    let new = effective_menu(&config, after)?;
    if old == new {
        return Ok(());
    }
    #[cfg(windows)]
    registry::refresh_adaptive(&old, &new)?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let exe = match registration_program() {
            Err(FliqError::MissingShellBinary(_)) => return Ok(()),
            result => result?,
        };
        let base = effective_menu(&config, &Usage::default())?;
        let translator = Translator::new(&config.language);
        #[cfg(target_os = "linux")]
        linux::refresh_installed(&exe, &translator, &base, &old, &new)?;
        #[cfg(target_os = "macos")]
        macos::refresh_installed(&exe, &translator, &base, &old, &new)?;
    }
    Ok(())
}

/// The configured menu and translator for the current user.
#[cfg(windows)]
pub(crate) fn current_menu(config: &Config) -> Result<(BTreeMap<String, Menu>, Translator)> {
    let menu = effective_menu(config, &Usage::load())?;
    Ok((menu, Translator::new(&config.language)))
}

// Explicit registration and automatic updates must not race each other.
fn menu_lock() -> Result<std::fs::File> {
    let path = crate::usage::path().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "configuration directory unavailable",
        )
    })?;
    crate::usage::lock(&path)
}

pub fn register() -> Result<usize> {
    let _lock = menu_lock()?;
    update(true)
}

/// Whether the classic menu belongs to this installation.
pub fn registered() -> bool {
    #[cfg(windows)]
    return registry::registered();
    #[cfg(not(windows))]
    false
}

pub fn unregister() -> Result<usize> {
    let _lock = menu_lock()?;
    update(false)
}

#[cfg(windows)]
fn update(register: bool) -> Result<usize> {
    registry::update(register)
}

#[cfg(target_os = "macos")]
fn update(register: bool) -> Result<usize> {
    macos::update(register)
}

#[cfg(target_os = "linux")]
fn update(register: bool) -> Result<usize> {
    linux::update(register)
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn update(_register: bool) -> Result<usize> {
    Err(FliqError::WindowsOnly)
}

/// One menu command and the extensions that offer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub operation: Operation,
    pub extensions: Vec<String>,
}

impl Item {
    /// A stable ASCII identifier such as `to-png` or `compress`.
    pub fn id(&self) -> String {
        match self.operation {
            Operation::Convert(to) => format!("to-{}", to.extension()),
            Operation::Action(action) => action.verb().to_owned(),
        }
    }

    pub fn label(&self, translator: &Translator) -> String {
        match self.operation {
            Operation::Convert(to) => translator.convert_to(&to.extension().to_ascii_uppercase()),
            Operation::Action(action) => translator.action_label(action),
        }
    }

    /// The CLI words before and after the selected files.
    pub fn args(&self) -> (&'static str, Option<&'static str>) {
        match self.operation {
            Operation::Convert(to) => ("convert", Some(to.extension())),
            Operation::Action(action) => (action.verb(), None),
        }
    }
}

// These backends currently require Windows FFmpeg packs or WIC. Unix
// PDF rendering is supported through the system PDFium library.
fn unix_source(ext: &str) -> bool {
    Format::from_extension_str(ext)
        .is_some_and(|f| !f.is_video() && !f.is_audio() && f != Format::Heic)
}

/// Windows reads the text and shows the window of these.
fn unix_action(action: Action) -> bool {
    !matches!(
        action,
        Action::ExtractText | Action::Custom | Action::ResizeWindow
    )
}

fn unix_sources(menu: &Menus) -> impl Iterator<Item = (&String, &Menu)> {
    menu.iter().filter(|(ext, _)| unix_source(ext))
}

/// Reject links and non-directories within the managed subtree before
/// visiting, replacing or removing any launcher.
fn check_dirs(root: &Path, dir: &Path) -> Result<()> {
    let dirs: Vec<_> = dir
        .ancestors()
        .take_while(|p| p.starts_with(root))
        .collect();
    for path in dirs.into_iter().rev() {
        match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_dir() => (),
            Ok(_) => return Err(FliqError::MenuConflict(path.to_owned())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

// Publish complete launchers without ever following or replacing a link.
fn write_file(path: &Path, contents: &str, executable: bool) -> Result<()> {
    use std::{fs, io::Write};
    let parent = path.parent().ok_or(FliqError::InvalidExecutablePath)?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(contents.as_bytes())?;
    #[cfg(unix)]
    if executable {
        use std::os::unix::fs::PermissionsExt;
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = executable;
    temp.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

/// Flatten a menu into unique commands. Commands sort by their best position
/// in any extension's menu, so adaptive ordering also moves them up here, and
/// ties keep the order in which they were first seen.
pub(crate) fn items(menu: &BTreeMap<String, Menu>) -> Vec<Item> {
    let mut ranked: Vec<(usize, Item)> = Vec::new();
    for (ext, entry) in unix_sources(menu) {
        let operations = entry.targets.iter().map(|&t| Operation::Convert(t)).chain(
            entry
                .actions
                .iter()
                .filter(|&&a| unix_action(a))
                .map(|&a| Operation::Action(a)),
        );
        for (position, operation) in operations.enumerate() {
            match ranked.iter_mut().find(|(_, i)| i.operation == operation) {
                Some((rank, item)) => {
                    *rank = (*rank).min(position);
                    item.extensions.push(ext.clone());
                }
                None => ranked.push((
                    position,
                    Item {
                        operation,
                        extensions: vec![ext.clone()],
                    },
                )),
            }
        }
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, item)| item).collect()
}

// Unix launchers are shared across extensions. Promote each winning target
// once, preserving deterministic order if several sources have different winners.
fn promoted(base: &Menus, menu: &Menus) -> Vec<Operation> {
    let mut result = Vec::new();
    for (ext, entry) in unix_sources(menu) {
        if let Some(first) = entry.targets.first() {
            let op = Operation::Convert(*first);
            if base.get(ext).and_then(|m| m.targets.first()) != Some(first) && !result.contains(&op)
            {
                result.push(op);
            }
        }
    }
    result
}

fn ranked_label(item: &Item, translator: &Translator, priority: &[Operation]) -> String {
    let label = item.label(translator);
    match priority.iter().position(|&op| op == item.operation) {
        Some(rank) => format!("{:02} - {label}", rank + 1),
        None => label,
    }
}

// Never refresh an absent, customized or foreign launcher. Preserve its
// executable bit when atomically replacing the generated text.
fn replace_generated(path: &std::path::Path, old: &str, new: &str) -> Result<bool> {
    use std::{fs, io::Write};
    if old == new
        || !matches!(fs::symlink_metadata(path), Ok(m) if m.is_file())
        || fs::read(path)? != old.as_bytes()
    {
        return Ok(false);
    }
    let Some(dir) = path.parent() else {
        return Ok(false);
    };
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(new.as_bytes())?;
    tmp.as_file()
        .set_permissions(fs::metadata(path)?.permissions())?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(true)
}

// Never search PATH or the working directory. An AppImage mount disappears
// at exit, so use the enclosing image only when this binary belongs to it.
fn launcher(
    current: &Path,
    windows: bool,
    app_dir: Option<&Path>,
    image: Option<&Path>,
) -> Result<PathBuf> {
    if windows {
        return Ok(current.with_file_name("fliqw.exe"));
    }
    if let Some(mount) = app_dir.filter(|dir| {
        dir.is_absolute() && current.parent().is_some_and(|p| p == dir.join("usr/bin"))
    }) {
        return image
            .filter(|path| path.is_absolute() && !path.starts_with(mount))
            .map(Path::to_owned)
            .ok_or(FliqError::InvalidAppImage);
    }
    Ok(current.with_file_name("fliq"))
}

fn launcher_path() -> Result<PathBuf> {
    let current = std::env::current_exe()?;
    #[cfg(target_os = "linux")]
    {
        let dir = std::env::var_os("APPDIR").map(PathBuf::from);
        let image = std::env::var_os("APPIMAGE").map(PathBuf::from);
        launcher(&current, false, dir.as_deref(), image.as_deref())
    }
    #[cfg(not(target_os = "linux"))]
    launcher(&current, cfg!(windows), None, None)
}

fn validate_program(path: PathBuf) -> Result<PathBuf> {
    if !path.is_file() {
        return Err(FliqError::MissingShellBinary(path));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.metadata()?.permissions().mode() & 0o111 == 0 {
            return Err(FliqError::MissingShellBinary(path));
        }
    }
    Ok(path)
}

/// Resolve the converter before the settings app persists a registration request.
pub fn registration_program() -> Result<PathBuf> {
    validate_program(launcher_path()?)
}

/// Number of extensions that show at least one command.
pub(crate) fn extension_count(menu: &BTreeMap<String, Menu>) -> usize {
    unix_sources(menu)
        .filter(|(_, m)| !m.targets.is_empty() || !m.actions.is_empty())
        .count()
}

/// Make a localized label safe as a single file name.
pub(crate) fn file_name(label: &str) -> String {
    label.replace(['/', ':', '\0'], "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_program_uses_the_installed_converter() {
        let current = std::env::current_exe().unwrap();
        let expected = current.with_file_name(if cfg!(windows) { "fliqw.exe" } else { "fliq" });
        match registration_program() {
            Ok(path) | Err(FliqError::MissingShellBinary(path)) => assert_eq!(path, expected),
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn settings_and_cli_resolve_same_program_or_report_missing_sibling() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Çalışma Masası");
        std::fs::create_dir(&dir).unwrap();
        for (windows, gui, cli, target) in [
            (true, "fliq-settings.exe", "fliq.exe", "fliqw.exe"),
            (false, "fliq-settings", "fliq", "fliq"),
        ] {
            let resolved = launcher(&dir.join(gui), windows, None, None).unwrap();
            assert_eq!(resolved, dir.join(target));
            assert_eq!(
                resolved,
                launcher(&dir.join(cli), windows, None, None).unwrap()
            );
            assert!(matches!(validate_program(resolved.clone()),
                Err(FliqError::MissingShellBinary(path)) if path == resolved));
        }
    }

    #[test]
    fn appimage_registration_survives_unmount_and_ignores_unrelated_environment() {
        let tmp = tempfile::tempdir().unwrap();
        let mount = tmp.path().join("mount");
        let image = tmp.path().join("fliQ Desktop.AppImage");
        let gui = mount.join("usr/bin/fliq-settings");
        let cli = mount.join("usr/bin/fliq");
        for binary in [&gui, &cli] {
            assert_eq!(
                launcher(binary, false, Some(&mount), Some(&image)).unwrap(),
                image
            );
            assert!(launcher(binary, false, Some(&mount), Some(&cli)).is_err());
            assert!(launcher(binary, false, Some(&mount), Some(Path::new("relative"))).is_err());
            assert!(launcher(binary, false, Some(&mount), None).is_err());
        }
        assert_eq!(
            launcher(
                &tmp.path().join("fliq-settings"),
                false,
                Some(&mount),
                Some(&image)
            )
            .unwrap(),
            tmp.path().join("fliq")
        );
    }

    #[test]
    fn embedded_menu_and_aliases() {
        let menu = load(EMBEDDED).unwrap();
        assert_eq!(menu.len(), 31);
        for (ext, entry) in &menu {
            if matches!(ext.as_str(), "jpg" | "jpeg" | "jfif" | "png" | "webp") {
                assert_eq!(
                    entry.actions,
                    [
                        Action::Compress,
                        Action::Resize,
                        Action::ResizeWindow,
                        Action::FitSize,
                        Action::Strip,
                        Action::Combine,
                        Action::ExtractText,
                        Action::Custom
                    ]
                );
            } else if matches!(ext.as_str(), "heic" | "heif" | "avif") {
                assert_eq!(
                    entry.actions,
                    [
                        Action::Resize,
                        Action::ResizeWindow,
                        Action::FitSize,
                        Action::Combine,
                        Action::ExtractText,
                        Action::Custom
                    ]
                );
            } else if Format::from_extension_str(ext).unwrap().is_video() {
                assert_eq!(
                    entry.actions,
                    [
                        Action::Extract,
                        Action::CompressVideo,
                        Action::FitVideo,
                        Action::Custom
                    ]
                );
            } else if ext == "pdf" {
                assert_eq!(
                    entry.actions,
                    [
                        Action::MergePdf,
                        Action::SplitPdf,
                        Action::ExtractPages,
                        Action::CompressPdf,
                        Action::ExtractText,
                        Action::Custom
                    ]
                );
            } else if matches!(ext.as_str(), "bmp" | "tif" | "tiff") {
                assert_eq!(
                    entry.actions,
                    [Action::Combine, Action::ExtractText, Action::Custom]
                );
            } else if Format::from_extension_str(ext).unwrap().is_picture() {
                assert_eq!(entry.actions, [Action::Combine]);
            } else {
                assert!(entry.actions.is_empty());
            }
        }
        assert_eq!(menu["jpeg"], menu["jpg"]);
        assert_eq!(menu["jfif"], menu["jpg"]);
        assert_eq!(menu["tif"], menu["tiff"]);
        assert_eq!(menu["heif"], menu["heic"]);
        assert_eq!(
            menu["webp"].targets,
            [
                Format::Png,
                Format::Jpeg,
                Format::Gif,
                Format::Ico,
                Format::Pdf
            ]
        );
        assert_eq!(
            menu["heic"].targets,
            [Format::Jpeg, Format::Png, Format::Webp, Format::Pdf]
        );
        for ext in ["jpg", "png", "webp", "gif", "bmp", "tiff", "heic", "avif"] {
            assert_eq!(menu[ext].targets.last(), Some(&Format::Pdf), "{ext}");
        }
        assert_eq!(menu["ico"].targets, [Format::Png]);
        assert_eq!(default_menu_with_aliases().unwrap(), menu);
    }

    #[test]
    fn default_menu_has_no_aliases() {
        let menu = default_menu().unwrap();
        assert_eq!(menu.len(), 27);
        for alias in ["jpeg", "jfif", "tif", "heif"] {
            assert!(!menu.contains_key(alias));
        }
        assert!(menu
            .keys()
            .all(|ext| Format::from_extension_str(ext).unwrap().extension() == ext));
    }

    #[test]
    fn rejects_unknown_targets_and_self_conversions() {
        for target in ["xyz", "jpeg", "jpg"] {
            let json = serde_json::json!({"version":2,"map":{"jpg":{"targets":[target],"actions":[]}},"aliases":{}});
            assert!(load(&json.to_string()).is_err());
        }
    }

    #[test]
    fn heic_allows_resize_and_fit_but_rejects_compress_and_strip() {
        let ok = serde_json::json!({"version":2,"map":{"heic":{"targets":["jpg","webp","pdf"],"actions":["resize","fit-size","combine"]}},"aliases":{}});
        assert!(load(&ok.to_string()).is_ok());
        for (ext, action) in [
            ("heic", "compress"),
            ("heic", "strip"),
            ("gif", "resize"),
            ("gif", "fit-size"),
        ] {
            let bad = serde_json::json!({"version":2,"map":{ext:{"targets":["png"],"actions":[action]}},"aliases":{}});
            assert!(load(&bad.to_string()).is_err(), "{ext} {action}");
        }
    }

    #[test]
    fn effective_menu_defaults_match_embedded() {
        assert_eq!(
            effective_menu(&Config::default(), &Usage::default()).unwrap(),
            load(EMBEDDED).unwrap()
        );
    }

    #[cfg(windows)]
    #[test]
    fn four_profiles_fit_in_the_classic_menu() {
        let mut config = Config::default();
        let profile = crate::profiles::all(&[]).next().unwrap();
        for count in 0..=4 {
            config.profiles = vec![profile.clone(); count];
            let menu = effective_menu(&config, &Usage::default()).unwrap();
            for (ext, entry) in &menu {
                let entries = entry.targets.len() + entry.actions.len();
                assert!(entries + 3 + count <= 16, "{ext}: {entries}");
            }
            // The window has these, so they make room for the profiles.
            assert!(menu["jpg"].actions.contains(&Action::Custom));
            assert!(menu["jpg"].actions.contains(&Action::Compress));
            assert!(menu["jpg"].actions.contains(&Action::ResizeWindow));
            let webp = &menu["webp"];
            assert_eq!(webp.targets.contains(&Format::Pdf), count < 1);
            assert_eq!(webp.actions.contains(&Action::FitSize), count < 2);
            assert_eq!(webp.actions.contains(&Action::Resize), count < 3);
            assert_eq!(webp.actions.contains(&Action::ExtractText), count < 4);
        }
    }

    #[test]
    fn hidden_actions_leave_every_menu_but_not_the_profiles() {
        let mut config = Config {
            hidden_actions: vec![Action::Resize, Action::Combine, Action::ExtractPages],
            ..Config::default()
        };
        let menu = effective_menu(&config, &Usage::default()).unwrap();
        assert_eq!(
            menu["jpeg"].actions,
            [
                Action::Compress,
                Action::ResizeWindow,
                Action::FitSize,
                Action::Strip,
                Action::ExtractText,
                Action::Custom
            ]
        );
        assert_eq!(
            menu["heic"].actions,
            [
                Action::ResizeWindow,
                Action::FitSize,
                Action::ExtractText,
                Action::Custom
            ]
        );
        assert!(menu["gif"].actions.is_empty());
        assert_eq!(
            menu["pdf"].actions,
            [
                Action::MergePdf,
                Action::SplitPdf,
                Action::CompressPdf,
                Action::ExtractText,
                Action::Custom
            ]
        );
        assert_eq!(menu["pdf"].targets, [Format::Png, Format::Jpeg]);
        assert!(shows_profiles("jpeg", &config) && !shows_profiles("gif", &config));
        // The room left by hidden entries lets WebP keep its PDF target.
        config.profiles = vec![crate::profiles::all(&[]).next().unwrap(); 4];
        config
            .hidden_actions
            .extend([Action::ExtractText, Action::Strip]);
        let menu = effective_menu(&config, &Usage::default()).unwrap();
        assert!(menu["webp"].targets.contains(&Format::Pdf));
        config.hidden_actions = vec![Action::Profile];
        assert!(!shows_profiles("jpeg", &config));
        let menu = effective_menu(&config, &Usage::default()).unwrap();
        assert_eq!(menu, load(EMBEDDED).unwrap());
    }

    #[test]
    fn effective_menu_applies_config_usage_and_aliases() {
        let mut config = Config::default();
        config.formats.insert(
            "webp".into(),
            vec!["ico".into(), "png".into(), "ico".into(), "mp3".into()],
        );
        config.formats.insert("jpg".into(), Vec::new());
        config.formats.insert("mp4".into(), Vec::new());
        config.formats.insert("heic".into(), vec!["jpg".into()]);
        let mut usage = Usage::default();
        usage
            .counts
            .entry("tiff".into())
            .or_default()
            .insert("webp".into(), 5);
        let menu = effective_menu(&config, &usage).unwrap();
        assert_eq!(menu["webp"].targets, [Format::Ico, Format::Png]);
        assert!(menu["jpg"].targets.is_empty());
        assert_eq!(
            menu["jpg"].actions,
            [
                Action::Compress,
                Action::Resize,
                Action::ResizeWindow,
                Action::FitSize,
                Action::Strip,
                Action::Combine,
                Action::ExtractText,
                Action::Custom
            ]
        );
        assert_eq!(menu["jpeg"], menu["jpg"]);
        assert_eq!(menu["jfif"], menu["jpg"]);
        assert_eq!(menu["heic"].targets, [Format::Jpeg]);
        assert_eq!(
            menu["heic"].actions,
            [
                Action::Resize,
                Action::ResizeWindow,
                Action::FitSize,
                Action::Combine,
                Action::ExtractText,
                Action::Custom
            ]
        );
        assert_eq!(menu["heif"], menu["heic"]);
        assert!(menu["mp4"].targets.is_empty());
        assert_eq!(
            menu["tiff"].targets,
            [Format::Webp, Format::Png, Format::Jpeg, Format::Pdf]
        );
        assert_eq!(menu["tif"], menu["tiff"]);
        // Adaptive ordering can be switched off.
        config.adaptive_ordering = false;
        let menu = effective_menu(&config, &usage).unwrap();
        assert_eq!(
            menu["tiff"].targets,
            [Format::Png, Format::Jpeg, Format::Webp, Format::Pdf]
        );
    }

    #[test]
    fn items_are_unique_and_follow_menu_rank() {
        let menu = default_menu().unwrap();
        let all = items(&menu);
        for (i, item) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|o| o.operation != item.operation));
        }
        let compress = all
            .iter()
            .find(|i| i.operation == Operation::Action(Action::Compress))
            .unwrap();
        assert_eq!(compress.extensions, ["jpg", "png", "webp"]);
        assert_eq!(compress.id(), "compress");
        assert_eq!(compress.args(), ("compress", None));
        let to_png = all
            .iter()
            .find(|i| i.operation == Operation::Convert(Format::Png))
            .unwrap();
        assert_eq!(to_png.id(), "to-png");
        assert_eq!(to_png.args(), ("convert", Some("png")));
        assert_eq!(to_png.label(&Translator::new("en")), "Convert to PNG");
        let to_pdf = all
            .iter()
            .find(|i| i.operation == Operation::Convert(Format::Pdf))
            .unwrap();
        for ext in ["bmp", "gif", "jpg", "png", "tiff", "webp"] {
            assert!(to_pdf.extensions.iter().any(|e| e == ext), "{ext}");
        }
        assert!(!to_pdf.extensions.iter().any(|e| e == "ico"));
        assert_eq!(file_name("a/b:c"), "a-b-c");
        assert_eq!(extension_count(&menu), 16);
        for unsupported in ["heif", "heic", "webm", "mp4", "mp3", "wav", "flac", "ogg"] {
            assert!(!all
                .iter()
                .any(|i| i.extensions.iter().any(|ext| ext == unsupported)));
        }
    }
}
