//! Linux file manager menus: Nautilus scripts, a KDE Dolphin service menu
//! and Nemo actions, all written under the user's XDG data directory.

use super::{extension_count, file_name, items, macos::shell_quote, write_file, Item, Menu};
use crate::{
    convert::{Action, Operation},
    error::{FliqError, Result},
    i18n::Translator,
};
use std::{
    collections::BTreeMap,
    env,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

const SCRIPT_MARKER: &str = "#!/bin/sh\n# fliq-managed\n";
const ENTRY_MARKER: &str = "X-Fliq-Managed=true";

/// MIME type for a menu extension, used by the KDE service menu.
pub(crate) fn mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tiff" | "tif" => "image/tiff",
        "ico" => "image/vnd.microsoft.icon",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "webm" => "video/webm",
        "wav" => "audio/x-wav",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "ogg" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "md" => "text/markdown",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "odt" => "application/vnd.oasis.opendocument.text",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pdf" => "application/pdf",
        "csv" => "text/csv",
        "svg" => "image/svg+xml",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "avif" => "image/avif",
        _ => return None,
    })
}

fn nautilus_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("nautilus").join("scripts").join("fliQ")
}

fn kde_file(data_dir: &Path) -> PathBuf {
    data_dir
        .join("kio")
        .join("servicemenus")
        .join("fliq.desktop")
}

fn nemo_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("nemo").join("actions")
}

/// Quote the executable for an `Exec=` key: Desktop Entry argument quoting,
/// then key file escaping of backslashes. KDE also needs `%` doubled.
fn exec_arg(arg: &str, percent: bool) -> String {
    let mut quoted = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    let quoted = quoted.replace('\\', r"\\");
    if percent {
        quoted.replace('%', "%%")
    } else {
        quoted
    }
}

/// Escape a key file string value such as `Name=`.
fn value(text: &str) -> String {
    text.replace('\\', r"\\")
        .replace('\n', r"\n")
        .replace('\r', r"\r")
        .replace('\t', r"\t")
}

fn exec(exe: &str, item: &Item, percent: bool) -> String {
    let (verb, to) = item.args();
    let option = to.map(|t| format!(" --to {t}")).unwrap_or_default();
    format!("{} {verb}{option} -- %F", exec_arg(exe, percent))
}

/// Local Nautilus selections arrive as separate arguments. The newline-
/// delimited environment variable cannot represent all legal file names.
fn nautilus_script(exe: &str, item: &Item, label: &str) -> String {
    let (verb, to) = item.args();
    let option = to.map(|t| format!(" --to {t}")).unwrap_or_default();
    format!(
        "{SCRIPT_MARKER}# {}\n[ \"$#\" -gt 0 ] || exit 0\nexec {} {verb}{option} -- \"$@\"\n",
        label.replace(['\n', '\r'], " "),
        shell_quote(exe),
    )
}

fn kde_entry(exe: &str, all: &[Item], translator: &Translator) -> String {
    let mut mimes: Vec<&str> = Vec::new();
    for m in all
        .iter()
        .flat_map(|i| &i.extensions)
        .filter_map(|e| mime(e))
    {
        if !mimes.contains(&m) {
            mimes.push(m);
        }
    }
    let ids: Vec<String> = all.iter().map(Item::id).collect();
    let mut entry = format!(
        "[Desktop Entry]\nType=Service\nX-KDE-ServiceTypes=KonqPopupMenu/Plugin\nMimeType={};\nActions={};\nX-KDE-Submenu=fliQ\n{ENTRY_MARKER}\n",
        mimes.join(";"),
        ids.join(";"),
    );
    for item in all {
        let _ = write!(
            entry,
            "\n[Desktop Action {}]\nName={}\nExec={}\n",
            item.id(),
            value(&item.label(translator)),
            exec(exe, item, true),
        );
    }
    entry
}

fn nemo_action(exe: &str, item: &Item, translator: &Translator) -> String {
    let selection = if matches!(
        item.operation,
        Operation::Action(Action::Combine | Action::MergePdf)
    ) {
        "m"
    } else {
        "any"
    };
    let mut extensions = String::new();
    for ext in &item.extensions {
        let _ = write!(extensions, "{ext};");
    }
    format!(
        "[Nemo Action]\nActive=true\nName={}\nComment=fliQ\nExec={}\nSelection={selection}\nExtensions={extensions}\nQuote=double\nEscapeSpaces=false\n{ENTRY_MARKER}\n",
        value(&item.label(translator)),
        exec(exe, item, false),
    )
}

fn check_layout(data: &Path) -> Result<()> {
    for dir in [
        nautilus_dir(data),
        nemo_dir(data),
        data.join("kio/servicemenus"),
    ] {
        super::check_dirs(data, &dir)?;
    }
    Ok(())
}

fn managed(path: &Path, script: bool) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if !m.is_file() => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
        _ => {}
    }
    match fs::read_to_string(path) {
        Ok(text) if script => Ok(text.starts_with(SCRIPT_MARKER)),
        Ok(text) => Ok(
            text.starts_with(if path.extension().is_some_and(|e| e == "desktop") {
                "[Desktop Entry]\nType=Service\n"
            } else {
                "[Nemo Action]\nActive=true\n"
            }) && text.lines().any(|l| l == ENTRY_MARKER),
        ),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Check all names before retiring the previous menu. Missing files are
/// always published with no-clobber semantics, even after the preflight.
pub fn register_in(
    data_dir: &Path,
    exe: &Path,
    menu: &BTreeMap<String, Menu>,
    translator: &Translator,
) -> Result<usize> {
    let exe = exe
        .to_str()
        .filter(|e| !e.contains(['\n', '\r', '\0']))
        .ok_or(FliqError::InvalidExecutablePath)?;
    check_layout(data_dir)?;
    let all = items(menu);
    let mut plan = Vec::new();
    for item in &all {
        let label = item.label(translator);
        plan.push((
            nautilus_dir(data_dir).join(file_name(&label)),
            nautilus_script(exe, item, &label),
            true,
        ));
        plan.push((
            nemo_dir(data_dir).join(format!("fliq-{}.nemo_action", item.id())),
            nemo_action(exe, item, translator),
            false,
        ));
    }
    if !all.is_empty() {
        plan.push((kde_file(data_dir), kde_entry(exe, &all, translator), true));
    }
    for (path, _, _) in &plan {
        match fs::symlink_metadata(path) {
            Ok(_) if !managed(path, path.starts_with(nautilus_dir(data_dir)))? => {
                return Err(FliqError::MenuConflict(path.clone()))
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    unregister_in(data_dir)?;
    for (path, body, executable) in plan {
        write_file(&path, &body, executable)?;
    }
    Ok(extension_count(menu))
}

fn remove_if(path: &Path, script: bool) -> Result<bool> {
    if !managed(path, script)? {
        return Ok(false);
    }
    fs::remove_file(path)?;
    Ok(true)
}

fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    match fs::read_dir(dir) {
        Ok(entries) => entries
            .map(|e| e.map(|e| e.path()))
            .collect::<io::Result<_>>()
            .map_err(Into::into),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// Remove only files fliQ wrote. Returns how many were removed.
pub fn unregister_in(data_dir: &Path) -> Result<usize> {
    check_layout(data_dir)?;
    let mut count = 0;
    let scripts = nautilus_dir(data_dir);
    for path in files(&scripts)? {
        if remove_if(&path, true)? {
            count += 1;
        }
    }
    // Leave the folder if the user put their own scripts in it.
    if count > 0 {
        let _ = fs::remove_dir(&scripts);
    }
    if remove_if(&kde_file(data_dir), false)? {
        count += 1;
    }
    for path in files(&nemo_dir(data_dir))? {
        let ours = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("fliq-") && n.ends_with(".nemo_action"));
        if ours && remove_if(&path, false)? {
            count += 1;
        }
    }
    Ok(count)
}

/// `$XDG_DATA_HOME`, or `~/.local/share` when it is unset or relative.
fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
    {
        return Ok(dir);
    }
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".local").join("share"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set").into())
}

#[cfg(target_os = "linux")]
pub(super) fn refresh_installed(
    exe: &Path,
    tr: &Translator,
    base: &super::Menus,
    old: &super::Menus,
    new: &super::Menus,
) -> Result<()> {
    refresh_in(&data_dir()?, exe, tr, base, old, new)
}

fn refresh_in(
    data: &Path,
    exe: &Path,
    tr: &Translator,
    base: &super::Menus,
    old: &super::Menus,
    new: &super::Menus,
) -> Result<()> {
    let exe = exe.to_str().ok_or(FliqError::InvalidExecutablePath)?;
    check_layout(data)?;
    let before = super::promoted(base, old);
    let after = super::promoted(base, new);
    if before == after {
        return Ok(());
    }
    let all = items(base);
    let kde = |priority: &[Operation]| {
        let mut ranked = all.clone();
        ranked.sort_by_key(|item| {
            priority
                .iter()
                .position(|op| *op == item.operation)
                .unwrap_or(usize::MAX)
        });
        kde_entry(exe, &ranked, tr)
    };
    super::replace_generated(&kde_file(data), &kde(&before), &kde(&after))?;
    for item in all {
        let original = item.label(tr);
        let previous = super::ranked_label(&item, tr, &before);
        let next = super::ranked_label(&item, tr, &after);
        if previous == next {
            continue;
        }
        let action = nemo_dir(data).join(format!("fliq-{}.nemo_action", item.id()));
        let nemo = |label: &str| {
            nemo_action(exe, &item, tr).replacen(
                &format!("Name={}", value(&original)),
                &format!("Name={}", value(label)),
                1,
            )
        };
        super::replace_generated(&action, &nemo(&previous), &nemo(&next))?;

        // Nautilus displays the filename. Link first so an existing user
        // script can never be replaced, even on a concurrent name collision.
        let scripts = nautilus_dir(data);
        let from = scripts.join(file_name(&previous));
        let to = scripts.join(file_name(&next));
        if matches!(fs::symlink_metadata(&from), Ok(m) if m.is_file())
            && fs::read(&from)? == nautilus_script(exe, &item, &original).as_bytes()
        {
            match fs::hard_link(&from, &to) {
                Ok(()) => fs::remove_file(from)?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}

/// Install or remove the file manager menus for the current user.
pub fn update(register: bool) -> Result<usize> {
    if Path::new("/.flatpak-info").exists() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Host menus require the native fliq binary or AppImage",
        )
        .into());
    }
    let data = data_dir()?;
    if register {
        let exe = super::registration_program()?;
        let config = crate::config::Config::load();
        let translator = Translator::new(&config.language);
        let base = super::effective_menu(&config, &crate::usage::Usage::default())?;
        let menu = super::effective_menu(&config, &crate::usage::Usage::load())?;
        let count = register_in(&data, &exe, &base, &translator)?;
        refresh_in(&data, &exe, &translator, &base, &base, &menu)?;
        Ok(count)
    } else {
        unregister_in(&data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        formats::Format,
        shell::{default_menu, default_menu_with_aliases},
        usage::Usage,
    };

    const EXE: &str = "/opt/My App's/fliq";

    fn register(dir: &Path, locale: &str) -> usize {
        let menu = default_menu_with_aliases().unwrap();
        register_in(dir, Path::new(EXE), &menu, &Translator::new(locale)).unwrap()
    }

    fn read(path: impl AsRef<Path>) -> String {
        let path = path.as_ref();
        fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn preflight_preserves_foreign_files_and_existing_menu() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        register(root, "en");
        let other = nautilus_dir(root).join("Remove location & metadata");
        for file in [
            kde_file(root),
            nautilus_dir(root).join("Convert to PNG"),
            nemo_dir(root).join("fliq-to-png.nemo_action"),
        ] {
            let original = fs::read(&file).unwrap();
            fs::write(&file, "private").unwrap();
            assert!(
                matches!(register_in(root,Path::new(EXE),&default_menu_with_aliases().unwrap(),&Translator::new("en")),Err(FliqError::MenuConflict(p)) if p==file)
            );
            assert!(other.is_file());
            unregister_in(root).unwrap();
            assert_eq!(read(&file), "private");
            fs::write(file, original).unwrap();
            register(root, "en");
        }
    }

    #[cfg(unix)]
    #[test]
    fn linked_directory_is_never_traversed() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("nautilus")).unwrap();
        assert!(unregister_in(root.path()).is_err());
        assert!(register_in(
            root.path(),
            Path::new(EXE),
            &default_menu_with_aliases().unwrap(),
            &Translator::new("en")
        )
        .is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn shell_keeps_each_selected_name_intact() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("fliQ's test");
        super::super::write_file(&exe, "#!/bin/sh\nprintf '%s\\0' \"$@\"\n", true).unwrap();
        register_in(
            tmp.path(),
            &exe,
            &default_menu_with_aliases().unwrap(),
            &Translator::new("en"),
        )
        .unwrap();
        let names = ["-v", "şehir ışıkları\n$(echo hello).webp"];
        let out = std::process::Command::new(nautilus_dir(tmp.path()).join("Convert to PNG"))
            .args(names)
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(
            out.stdout,
            ["convert", "--to", "png", "--", names[0], names[1], ""]
                .join("\0")
                .as_bytes()
        );
    }

    #[test]
    fn nautilus_scripts_pass_selection_as_arguments() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(register(dir.path(), "en"), 19);
        let scripts = nautilus_dir(dir.path());
        let menu = default_menu_with_aliases().unwrap();
        assert_eq!(files(&scripts).unwrap().len(), items(&menu).len());
        let script = read(scripts.join("Convert to PNG"));
        assert!(script.starts_with("#!/bin/sh\n# fliq-managed\n# Convert to PNG\n"));
        assert!(!script.contains("NAUTILUS_SCRIPT_SELECTED_FILE_PATHS"));
        assert!(script.ends_with("exec '/opt/My App'\\''s/fliq' convert --to png -- \"$@\"\n"));
        assert!(!script.contains("eval"));
        assert!(!script.contains("for f in $"));
        let strip = read(scripts.join("Remove location & metadata"));
        assert!(strip.ends_with("exec '/opt/My App'\\''s/fliq' strip -- \"$@\"\n"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(scripts.join("Convert to PNG"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    #[test]
    fn kde_service_menu_is_a_valid_desktop_entry() {
        let dir = tempfile::tempdir().unwrap();
        register(dir.path(), "en");
        let entry = read(kde_file(dir.path()));
        let mut lines = entry.lines();
        assert_eq!(lines.next(), Some("[Desktop Entry]"));
        for line in [
            "Type=Service",
            "X-KDE-ServiceTypes=KonqPopupMenu/Plugin",
            "X-KDE-Submenu=fliQ",
            ENTRY_MARKER,
            "[Desktop Action to-png]",
            "Name=Convert to PNG",
            r#"Exec="/opt/My App's/fliq" convert --to png -- %F"#,
            "[Desktop Action combine-pdf]",
            "Name=Combine into PDF",
            r#"Exec="/opt/My App's/fliq" combine-pdf -- %F"#,
        ] {
            assert!(entry.lines().any(|l| l == line), "{line}\n{entry}");
        }
        let mimes = entry
            .lines()
            .find_map(|l| l.strip_prefix("MimeType="))
            .unwrap();
        assert!(mimes.ends_with(';'));
        for mime in ["image/webp", "image/jpeg", "application/pdf"] {
            assert_eq!(mimes.matches(&format!("{mime};")).count(), 1, "{mime}");
        }
        let actions = entry
            .lines()
            .find_map(|l| l.strip_prefix("Actions="))
            .unwrap();
        let ids: Vec<_> = actions.trim_end_matches(';').split(';').collect();
        assert_eq!(ids.len(), entry.matches("[Desktop Action ").count());
        for id in &ids {
            assert!(entry.contains(&format!("[Desktop Action {id}]")), "{id}");
        }
    }

    #[test]
    fn exec_quoting_escapes_special_characters() {
        assert_eq!(exec_arg("/usr/bin/fliq", true), r#""/usr/bin/fliq""#);
        assert_eq!(
            exec_arg(r#"/opt/a "b" $c\d%"#, true),
            r#""/opt/a \\"b\\" \\$c\\\\d%%""#
        );
        assert_eq!(exec_arg("/opt/50%/fliq", false), r#""/opt/50%/fliq""#);
        assert_eq!(value("a\\b\nc"), r"a\\b\nc");
        assert!(register_in(
            Path::new("unused"),
            Path::new("/opt/bad\nname"),
            &BTreeMap::new(),
            &Translator::new("en")
        )
        .is_err());
    }

    #[test]
    fn nemo_actions_filter_by_extension() {
        let dir = tempfile::tempdir().unwrap();
        register(dir.path(), "en");
        let actions = nemo_dir(dir.path());
        let to_png = read(actions.join("fliq-to-png.nemo_action"));
        let mut lines = to_png.lines();
        assert_eq!(lines.next(), Some("[Nemo Action]"));
        for line in [
            "Name=Convert to PNG",
            r#"Exec="/opt/My App's/fliq" convert --to png -- %F"#,
            "Selection=any",
            "Quote=double",
            "EscapeSpaces=false",
            ENTRY_MARKER,
        ] {
            assert!(to_png.lines().any(|l| l == line), "{line}\n{to_png}");
        }
        let extensions = to_png
            .lines()
            .find_map(|l| l.strip_prefix("Extensions="))
            .unwrap();
        assert!(extensions.ends_with(';'));
        for ext in ["webp", "jpg", "jpeg", "pdf"] {
            assert!(extensions.split(';').any(|e| e == ext), "{ext}");
        }
        assert!(!extensions.split(';').any(|e| e == "png"));
        let combine = read(actions.join("fliq-combine-pdf.nemo_action"));
        assert!(combine.lines().any(|l| l == "Selection=m"));
        assert!(combine
            .lines()
            .any(|l| l == r#"Exec="/opt/My App's/fliq" combine-pdf -- %F"#));
        let to_pdf = read(actions.join("fliq-to-pdf.nemo_action"));
        assert!(to_pdf.lines().any(|l| l == "Selection=any"));
        let pdf_exts = to_pdf
            .lines()
            .find_map(|l| l.strip_prefix("Extensions="))
            .unwrap();
        for ext in [
            "bmp", "gif", "jfif", "jpeg", "jpg", "png", "tif", "tiff", "webp",
        ] {
            assert!(pdf_exts.split(';').any(|e| e == ext), "{ext}");
        }
        for excluded in ["ico", "heic", "heif", "pdf"] {
            assert!(!pdf_exts.split(';').any(|e| e == excluded), "{excluded}");
        }
        assert!(!actions.join("fliq-extract-audio.nemo_action").exists());
        assert!(!extensions.contains("heif"));
    }

    #[test]
    fn turkish_labels_everywhere() {
        let dir = tempfile::tempdir().unwrap();
        register(dir.path(), "tr");
        let scripts = nautilus_dir(dir.path());
        for name in [
            "PNG biçimine dönüştür",
            "Sıkıştır",
            "Konum ve meta verileri kaldır",
            "PDF olarak birleştir",
        ] {
            assert!(scripts.join(name).is_file(), "{name}");
        }
        let entry = read(kde_file(dir.path()));
        assert!(entry.lines().any(|l| l == "Name=PNG biçimine dönüştür"));
        assert!(entry.lines().any(|l| l == "Name=Sıkıştır"));
        let nemo = read(nemo_dir(dir.path()).join("fliq-strip.nemo_action"));
        assert!(nemo
            .lines()
            .any(|l| l == "Name=Konum ve meta verileri kaldır"));
        // Switching back to English replaces the Turkish scripts.
        register(dir.path(), "en");
        assert!(!scripts.join("Sıkıştır").exists());
        assert!(scripts.join("Compress").is_file());
    }

    #[test]
    fn refresh_promotes_and_restores_only_owned_launchers() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let tr = Translator::new("en");
        let exe = Path::new(EXE);
        let base = default_menu_with_aliases().unwrap();
        let mut adapted = base.clone();
        adapted.get_mut("webp").unwrap().targets.rotate_right(1);
        let promote = |bin: &Path| refresh_in(dir, bin, &tr, &base, &base, &adapted).unwrap();

        promote(exe);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        register_in(dir, exe, &base, &tr).unwrap();
        let kde = kde_file(dir);
        let nemo = nemo_dir(dir).join("fliq-to-pdf.nemo_action");
        let script = nautilus_dir(dir).join("Convert to PDF");
        let ranked = nautilus_dir(dir).join("01 - Convert to PDF");
        let original = read(&kde);
        promote(Path::new("/other/fliq"));
        assert_eq!(read(&kde), original);
        assert!(script.is_file() && !ranked.exists());
        promote(exe);
        assert!(read(&kde).contains("Actions=to-pdf;"));
        assert!(read(&nemo).contains("Name=01 - Convert to PDF"));
        assert!(!script.exists() && ranked.is_file());
        refresh_in(dir, exe, &tr, &base, &adapted, &base).unwrap();
        assert_eq!(read(&kde), original);
        assert!(script.is_file() && !ranked.exists());
        fs::write(&ranked, "mine").unwrap();
        fs::write(&nemo, "custom").unwrap();
        promote(exe);
        assert_eq!(read(&ranked), "mine");
        assert_eq!(read(&nemo), "custom");
        assert!(script.is_file());
    }

    #[test]
    fn adaptive_ordering_reaches_kde_actions() {
        let base = default_menu().unwrap();
        let mut menu = BTreeMap::new();
        menu.insert("webp".to_owned(), base["webp"].clone());
        let actions = |menu: &BTreeMap<String, Menu>| {
            let entry = kde_entry(EXE, &items(menu), &Translator::new("en"));
            entry
                .lines()
                .find_map(|l| l.strip_prefix("Actions="))
                .unwrap()
                .to_owned()
        };
        assert_eq!(
            actions(&menu),
            "to-png;to-jpg;to-gif;to-ico;to-pdf;compress;resize;fit-size;strip;combine-pdf;"
        );
        let mut usage = Usage::default();
        usage
            .counts
            .entry("webp".into())
            .or_default()
            .insert("ico".into(), 5);
        let entry = menu.get_mut("webp").unwrap();
        usage.reorder_targets("webp", &mut entry.targets, true);
        assert_eq!(entry.targets[0], Format::Ico);
        assert_eq!(
            actions(&menu),
            "to-ico;to-png;to-jpg;to-gif;to-pdf;compress;resize;fit-size;strip;combine-pdf;"
        );
    }

    #[test]
    fn unregister_keeps_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        let unrelated = [
            nautilus_dir(data).join("my-script"),
            data.join("nautilus/scripts/Other script"),
            data.join("kio/servicemenus/other.desktop"),
            nemo_dir(data).join("other.nemo_action"),
            nemo_dir(data).join("fliq-custom.nemo_action"),
        ];
        for path in &unrelated {
            write_file(path, "#!/bin/sh\necho mine\n", false).unwrap();
        }
        register(data, "en");
        let menu = default_menu_with_aliases().unwrap();
        let ours = 2 * items(&menu).len() + 1;
        assert_eq!(unregister_in(data).unwrap(), ours);
        for path in &unrelated {
            assert!(path.is_file(), "{}", path.display());
        }
        assert!(!kde_file(data).exists());
        assert_eq!(files(&nautilus_dir(data)).unwrap().len(), 1);
        assert_eq!(files(&nemo_dir(data)).unwrap().len(), 2);
        assert_eq!(unregister_in(data).unwrap(), 0);
        // With no user files left, the fliQ script folder disappears too.
        fs::remove_file(&unrelated[0]).unwrap();
        register(data, "en");
        unregister_in(data).unwrap();
        assert!(!nautilus_dir(data).exists());
    }
}
