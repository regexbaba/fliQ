use super::{current_menu, load, Menu, EMBEDDED};
use crate::{
    config::Config,
    error::{FliqError, Result},
    i18n::Translator,
};
use std::io::ErrorKind;
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE},
    RegKey,
};

fn root(ext: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\fliQ")
}

#[derive(Debug, PartialEq, Eq)]
enum Value {
    Text(String),
    Dword(u32),
}
type Entry = (String, &'static str, Value);

const PROTOCOL: &str = r"Software\Classes\fliq-open";

fn protocol_command(exe: &str) -> String {
    format!(r#""{exe}" reveal "%1""#)
}

fn update_protocol(hkcu: &RegKey, exe: &str, register: bool) -> Result<()> {
    let command = protocol_command(exe);
    if register {
        let key = hkcu.create_subkey(PROTOCOL)?.0;
        key.set_value("", &"URL:fliQ output folder")?;
        key.set_value("URL Protocol", &"")?;
        key.create_subkey(r"shell\open\command")?
            .0
            .set_value("", &command)?;
    } else {
        let path = format!(r"{PROTOCOL}\shell\open\command");
        match hkcu
            .open_subkey(path)
            .and_then(|key| key.get_value::<String, _>(""))
        {
            Ok(value) if value == command => hkcu.delete_subkey_all(PROTOCOL)?,
            Ok(_) => (),
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn entries(
    ext: &str,
    menu: &Menu,
    exe: &str,
    translator: &Translator,
    config: &Config,
) -> Vec<Entry> {
    use Value::{Dword, Text};
    let base = root(ext);
    let mut values = vec![
        (base.clone(), "MUIVerb", Text("fliQ".into())),
        (base.clone(), "Icon", Text(format!("{exe},0"))),
        (base.clone(), "SubCommands", Text(String::new())),
    ];
    let formats = menu.targets.iter().map(|format| {
        let target = format.extension();
        (
            target,
            translator.convert_to(&target.to_ascii_uppercase()),
            format!(r#""{exe}" convert "%1" --to {target}"#),
        )
    });
    let actions = menu.actions.iter().map(|action| {
        let verb = action.verb();
        (
            verb,
            translator.menu_label(*action, config),
            format!(r#""{exe}" {verb} "%1""#),
        )
    });
    for (index, (name, label, command)) in formats.chain(actions).enumerate() {
        let key = format!(r"{base}\shell\{:02}_{name}", index + 1);
        if index == menu.targets.len() && index > 0 {
            values.push((key.clone(), "CommandFlags", Dword(0x20)));
        }
        values.push((key.clone(), "MUIVerb", Text(label)));
        values.push((key.clone(), "MultiSelectModel", Text("Player".into())));
        values.push((format!(r"{key}\command"), "", Text(command)));
    }
    values
}

fn profile_entries(ext: &str, menu: &Menu, exe: &str, locale: &str, config: &Config) -> Vec<Entry> {
    use Value::{Dword, Text};
    let mut values = Vec::new();
    if super::shows_profiles(ext, config) {
        for (i, p) in crate::profiles::all(&config.profiles).enumerate() {
            let index = menu.targets.len() + menu.actions.len() + 1 + i;
            let key = format!(r"{}\shell\{index:02}_profile_{}", root(ext), p.id);
            if i == 0 && index > 1 {
                values.push((key.clone(), "CommandFlags", Dword(0x20)));
            }
            values.push((
                key.clone(),
                "MUIVerb",
                Text(crate::profiles::label(&p, locale)),
            ));
            values.push((key.clone(), "MultiSelectModel", Text("Player".into())));
            values.push((
                format!(r"{key}\command"),
                "",
                Text(format!(r#""{exe}" profile --id {} "%1""#, p.id)),
            ));
        }
    }
    values
}

/// Delete a fliQ menu key. With `exe`, only a key pointing at that binary is removed.
fn remove(hkcu: &RegKey, path: &str, exe: Option<&str>) -> Result<bool> {
    match hkcu.open_subkey(path) {
        Ok(key) => {
            if key.get_value::<String, _>("MUIVerb")? != "fliQ" {
                return Ok(false);
            }
            if let Some(exe) = exe {
                if key.get_value::<String, _>("Icon")? != format!("{exe},0") {
                    return Ok(false);
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    hkcu.delete_subkey_all(path)?;
    Ok(true)
}

// The target suffix makes the new names disjoint from all other verbs,
// even when two targets swap positions. Actions and their separator stay put.
fn renames(old: &Menu, new: &Menu) -> Vec<(String, String)> {
    old.targets
        .iter()
        .enumerate()
        .filter_map(|(index, target)| {
            let position = new.targets.iter().position(|t| t == target)?;
            let name = |n: usize| format!("{:02}_{}", n + 1, target.extension());
            (index != position).then(|| (name(index), name(position)))
        })
        .collect()
}

fn reorder(root_key: &RegKey, exe: &str, old: &Menu, new: &Menu) -> Result<bool> {
    if root_key.get_value::<String, _>("MUIVerb")? != "fliQ"
        || root_key.get_value::<String, _>("Icon")? != format!("{exe},0")
    {
        return Ok(false);
    }
    let shell = root_key.open_subkey_with_flags("shell", KEY_READ | KEY_WRITE)?;
    let changes = renames(old, new);
    for (name, _) in &changes {
        let Some((_, target)) = name.split_once('_') else {
            return Ok(false);
        };
        let command: String = shell
            .open_subkey(format!(r"{name}\command"))?
            .get_value("")?;
        if command != format!(r#""{exe}" convert "%1" --to {target}"#) {
            return Ok(false);
        }
    }
    for (index, (from, to)) in changes.iter().enumerate() {
        if let Err(e) = shell.rename_subkey(from, to) {
            for (original, moved) in changes[..index].iter().rev() {
                if let Err(rollback) = shell.rename_subkey(moved, original) {
                    crate::log::report(&format!("Could not restore {original}: {rollback}"));
                }
            }
            return Err(e.into());
        }
    }
    Ok(!changes.is_empty())
}

/// Reorder only existing verbs owned by this installation. Never create
/// registry keys or modify the protocol handler during a conversion.
pub(super) fn refresh_adaptive(old: &super::Menus, new: &super::Menus) -> Result<()> {
    // A process with a redirected profile must not reorder the real user's menu.
    let profile = directories::BaseDirs::new().map(|d| d.config_dir().join("fliQ"));
    if profile.is_none() || profile != crate::config::config_dir() {
        return Ok(());
    }
    let exe = match super::registration_program() {
        Err(FliqError::MissingShellBinary(_)) => return Ok(()),
        result => result?,
    };
    let exe = exe.to_str().ok_or(FliqError::InvalidExecutablePath)?;
    if refresh_in(&RegKey::predef(HKEY_CURRENT_USER), exe, old, new) {
        refresh();
    }
    Ok(())
}

fn refresh_in(hkcu: &RegKey, exe: &str, old: &super::Menus, new: &super::Menus) -> bool {
    let mut changed = false;
    for (ext, menu) in new {
        let Some(previous) = old.get(ext).filter(|m| *m != menu) else {
            continue;
        };
        match hkcu
            .open_subkey(root(ext))
            .map_err(FliqError::from)
            .and_then(|key| reorder(&key, exe, previous, menu))
        {
            Ok(updated) => changed |= updated,
            Err(FliqError::Io(e)) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => crate::log::report(&format!("Could not reorder .{ext}: {e}")),
        }
    }
    changed
}

fn refresh() {
    // SAFETY: An association change has no item pointers.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

pub(crate) fn update(register: bool) -> Result<usize> {
    // Uninstall must still find owned keys after the worker has been removed.
    let exe = if register {
        super::registration_program()?
    } else {
        super::launcher_path()?
    };
    let exe = exe.to_str().ok_or(FliqError::InvalidExecutablePath)?;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let count = if register {
        let config = Config::load();
        let (menu, translator) = current_menu(&config)?;
        register_in(&hkcu, exe, &menu, &translator, &config)?
    } else {
        unregister_in(&hkcu, exe)?
    };
    refresh();
    Ok(count)
}

/// Whether this installation owns the classic menu now.
pub(super) fn registered() -> bool {
    let Ok(exe) = super::registration_program() else {
        return false;
    };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    exe.to_str().is_some_and(|exe| registered_in(&hkcu, exe))
}

fn registered_in(hkcu: &RegKey, exe: &str) -> bool {
    // Registration always writes the protocol, even when the user hid
    // everything and no file type has a menu left.
    let protocol = hkcu
        .open_subkey(format!(r"{PROTOCOL}\shell\open\command"))
        .and_then(|key| key.get_value::<String, _>(""));
    if protocol.is_ok_and(|command| command == protocol_command(exe)) {
        return true;
    }
    load(EMBEDDED).is_ok_and(|menu| {
        menu.keys().any(|ext| {
            hkcu.open_subkey(root(ext))
                .and_then(|key| key.get_value::<String, _>("Icon"))
                .is_ok_and(|icon| icon == format!("{exe},0"))
        })
    })
}

fn register_in(
    hkcu: &RegKey,
    exe: &str,
    menu: &super::Menus,
    translator: &Translator,
    config: &Config,
) -> Result<usize> {
    let mut count = 0;
    for (ext, entry) in menu {
        // Rewrite from scratch so disabled or reordered targets leave no stale verbs.
        remove(hkcu, &root(ext), None)?;
        if entry.targets.is_empty()
            && entry.actions.is_empty()
            && !super::shows_profiles(ext, config)
        {
            continue;
        }
        for (key, name, value) in entries(ext, entry, exe, translator, config)
            .into_iter()
            .chain(profile_entries(
                ext,
                entry,
                exe,
                translator.locale(),
                config,
            ))
        {
            let key = hkcu.create_subkey(key)?.0;
            match value {
                Value::Text(text) => key.set_value(name, &text)?,
                Value::Dword(number) => key.set_value(name, &number)?,
            }
        }
        count += 1;
    }
    update_protocol(hkcu, exe, true)?;
    Ok(count)
}

fn unregister_in(hkcu: &RegKey, exe: &str) -> Result<usize> {
    let mut count = 0;
    // Every shipped extension, even ones the user disabled since registering.
    for ext in load(EMBEDDED)?.keys() {
        if remove(hkcu, &root(ext), Some(exe))? {
            count += 1;
        }
    }
    update_protocol(hkcu, exe, false)?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> Translator {
        Translator::new("en")
    }

    fn text(value: &Value) -> &str {
        match value {
            Value::Text(text) => text,
            Value::Dword(_) => "",
        }
    }

    #[test]
    fn private_hive_install_upgrade_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let hive = RegKey::load_app_key(dir.path().join("install.dat"), true).unwrap();
        let old = r"C:\Önceki konum\fliqw.exe";
        let new = r"C:\Yeni konum\fliqw.exe";
        let mut menu = load(EMBEDDED).unwrap();
        let command =
            |key: &str| -> String { hive.open_subkey(key).unwrap().get_value("").unwrap() };
        let png = format!(r"{}\shell\01_png\command", root("webp"));
        let protocol = format!(r"{PROTOCOL}\shell\open\command");
        let count = register_in(&hive, old, &menu, &en(), &Config::default()).unwrap();
        assert_eq!(count, menu.len());
        assert_eq!(command(&png), format!(r#""{old}" convert "%1" --to png"#));
        assert_eq!(command(&protocol), protocol_command(old));

        // Re-register at another path with one target disabled and a new locale.
        menu.get_mut("webp").unwrap().targets.remove(0);
        let tr = Translator::new("tr");
        assert_eq!(
            register_in(&hive, new, &menu, &tr, &Config::default()).unwrap(),
            count
        );
        assert!(hive.open_subkey(&png).is_err());
        let jpg = format!(r"{}\shell\01_jpg", root("webp"));
        let label: String = hive
            .open_subkey(&jpg)
            .unwrap()
            .get_value("MUIVerb")
            .unwrap();
        assert_eq!(label, tr.convert_to("JPG"));
        assert_eq!(
            command(&format!(r"{jpg}\command")),
            format!(r#""{new}" convert "%1" --to jpg"#)
        );
        assert_eq!(unregister_in(&hive, old).unwrap(), 0);
        assert_eq!(command(&protocol), protocol_command(new));
        for ext in menu.keys() {
            let icon: String = hive
                .open_subkey(root(ext))
                .unwrap()
                .get_value("Icon")
                .unwrap();
            assert_eq!(icon, format!("{new},0"));
        }
        assert!(registered_in(&hive, new) && !registered_in(&hive, old));
        assert_eq!(unregister_in(&hive, new).unwrap(), count);
        assert!(!registered_in(&hive, new));
        assert!(hive.open_subkey(PROTOCOL).is_err());
        assert!(menu.keys().all(|ext| hive.open_subkey(root(ext)).is_err()));
        assert_eq!(unregister_in(&hive, new).unwrap(), 0);
    }

    #[test]
    fn hidden_actions_leave_the_registry_and_a_menu_can_disappear() {
        use crate::convert::Action;
        let dir = tempfile::tempdir().unwrap();
        let hive = RegKey::load_app_key(dir.path().join("hidden.dat"), true).unwrap();
        let exe = r"C:\Test App\fliqw.exe";
        let verbs = |ext: &str| -> Vec<String> {
            hive.open_subkey(format!(r"{}\shell", root(ext)))
                .map(|key| key.enum_keys().map(|name| name.unwrap()).collect())
                .unwrap_or_default()
        };
        let install = |config: &Config| {
            let menu = crate::shell::effective_menu(config, &Default::default()).unwrap();
            register_in(&hive, exe, &menu, &en(), config).unwrap()
        };
        let all = install(&Config::default());
        assert_eq!(verbs("jpg").len(), 15);

        let mut config = Config {
            hidden_actions: vec![
                Action::Resize,
                Action::Strip,
                Action::Combine,
                Action::ExtractText,
            ],
            ..Config::default()
        };
        config.formats.insert("jpg".into(), vec!["png".into()]);
        config.formats.insert("gif".into(), vec![]);
        assert_eq!(install(&config), all - 1);
        assert_eq!(
            verbs("jpg"),
            [
                "01_png",
                "02_compress",
                "03_resize-window",
                "04_fit-size",
                "05_custom",
                "06_profile_web",
                "07_profile_email",
                "08_profile_social"
            ]
        );
        assert!(hive.open_subkey(root("gif")).is_err());

        // Profiles stay even when they are all that is left.
        config.formats.insert("heic".into(), vec![]);
        config
            .hidden_actions
            .extend([Action::ResizeWindow, Action::FitSize, Action::Custom]);
        install(&config);
        assert_eq!(verbs("heic").len(), 3);
        config.hidden_actions.push(Action::Profile);
        install(&config);
        assert!(hive.open_subkey(root("heic")).is_err());
        assert_eq!(verbs("jpg"), ["01_png", "02_compress"]);

        // With nothing left the menu is still installed, so it can come back.
        for ext in load(EMBEDDED).unwrap().keys() {
            config.formats.insert(ext.clone(), vec![]);
        }
        config.hidden_actions = vec![
            Action::Compress,
            Action::Resize,
            Action::ResizeWindow,
            Action::FitSize,
            Action::Profile,
            Action::Strip,
            Action::Extract,
            Action::Combine,
            Action::CompressVideo,
            Action::FitVideo,
            Action::MergePdf,
            Action::SplitPdf,
            Action::ExtractPages,
            Action::CompressPdf,
            Action::ExtractText,
            Action::Custom,
        ];
        assert_eq!(install(&config), 0);
        assert!(registered_in(&hive, exe));
        config.hidden_actions.clear();
        assert!(install(&config) > 0);
        unregister_in(&hive, exe).unwrap();
        assert!(hive.open_subkey(root("jpg")).is_err());
        assert!(!registered_in(&hive, exe));
    }

    #[test]
    fn private_hive_refresh_does_not_create_or_take_over_menus() {
        let dir = tempfile::tempdir().unwrap();
        let hive = RegKey::load_app_key(dir.path().join("test.dat"), true).unwrap();
        let exe = r"C:\Çalışma Masası\fliqw.exe";
        let old = load(EMBEDDED).unwrap();
        let mut new = old.clone();
        for ext in ["webp", "jpg", "jpeg", "jfif"] {
            new.get_mut(ext).unwrap().targets.rotate_right(1);
        }
        assert!(!refresh_in(&hive, exe, &old, &new));
        assert_eq!(hive.enum_keys().count(), 0);
        for (ext, bin) in [("webp", exe), ("jpeg", exe), ("jpg", "foreign.exe")] {
            for (name, key, value) in entries(ext, &old[ext], bin, &en(), &Config::default()) {
                let k = hive.create_subkey(name).unwrap().0;
                match value {
                    Value::Text(s) => k.set_value(key, &s).unwrap(),
                    Value::Dword(n) => k.set_value(key, &n).unwrap(),
                }
            }
        }
        let exists = |ext, verb| {
            hive.open_subkey(format!(r"{}\shell\{verb}", root(ext)))
                .is_ok()
        };
        assert!(refresh_in(&hive, exe, &old, &new));
        assert!(exists("webp", "01_pdf") && exists("webp", "06_compress"));
        assert!(!exists("webp", "01_png"));
        assert!(exists("jpeg", "01_pdf") && exists("jpg", "01_png"));
        assert!(hive.open_subkey(root("jfif")).is_err());
        assert!(hive.open_subkey(PROTOCOL).is_err());
        assert!(refresh_in(&hive, exe, &new, &old));
        assert!(exists("webp", "01_png") && exists("jpeg", "01_png"));
    }

    #[test]
    fn promotion_and_reset_are_inverse_and_preserve_action_keys() {
        let menu = load(EMBEDDED).unwrap();
        let old = &menu["webp"];
        let mut new = old.clone();
        new.targets[..3].rotate_right(1);
        let moves = renames(old, &new);
        assert_eq!(
            moves,
            [
                ("01_png".into(), "02_png".into()),
                ("02_jpg".into(), "03_jpg".into()),
                ("03_gif".into(), "01_gif".into())
            ]
        );
        let reset = renames(&new, old);
        for (from, to) in moves {
            assert!(reset.contains(&(to, from)));
        }
        assert!(renames(old, old).is_empty());
    }

    #[test]
    fn video_actions_follow_conversion_verbs() {
        let menu = load(EMBEDDED).unwrap();
        let values = entries("mp4", &menu["mp4"], "fliqw.exe", &en(), &Config::default());
        assert!(values
            .iter()
            .any(|(key, _, value)| key.ends_with(r"05_extract-audio\command")
                && value == &Value::Text(r#""fliqw.exe" extract-audio "%1""#.into())));
    }
    #[test]
    fn folder_protocol_quotes_both_arguments() {
        assert_eq!(
            protocol_command(r"C:\Test App\fliqw.exe"),
            r#""C:\Test App\fliqw.exe" reveal "%1""#
        );
    }

    #[test]
    fn classic_profile_commands_quote_paths_and_exclude_labels() {
        let menus = load(EMBEDDED).unwrap();
        let exe = r"C:\Test App\fliqw.exe";
        let entries = profile_entries("jpeg", &menus["jpeg"], exe, "tr", &Config::default());
        assert!(entries
            .iter()
            .any(|(_, _, v)| matches!(v,Value::Text(t) if t=="Profil · E-posta")));
        assert!(entries.iter().any(|(_,_,v)|matches!(v,Value::Text(t) if t==r#""C:\Test App\fliqw.exe" profile --id web "%1""#)));
        for ext in ["heic", "heif"] {
            let heic_profiles = profile_entries(ext, &menus[ext], exe, "en", &Config::default());
            assert!(heic_profiles.iter().any(
                |(path, name, _)| path.ends_with(r"\11_profile_web") && *name == "CommandFlags"
            ));
            assert!(heic_profiles.iter().any(|(_, _, v)| matches!(v, Value::Text(t) if t == r#""C:\Test App\fliqw.exe" profile --id web "%1""#)));
            let heic_entries = super::entries(ext, &menus[ext], exe, &en(), &Config::default());
            assert!(heic_entries
                .iter()
                .any(|(path, _, _)| path.ends_with(r"\04_pdf")));
            assert!(heic_entries
                .iter()
                .any(|(path, _, _)| path.ends_with(r"\05_resize")));
            assert!(heic_entries
                .iter()
                .any(|(path, _, _)| path.ends_with(r"\07_fit-size")));
            assert!(!heic_entries
                .iter()
                .any(|(path, _, _)| path.contains("_compress") || path.contains("_strip")));
        }
        assert!(profile_entries("gif", &menus["gif"], exe, "en", &Config::default()).is_empty());
    }

    #[test]
    fn webp_registry_snapshot() {
        let menu = load(EMBEDDED).unwrap();
        let values = entries(
            "webp",
            &menu["webp"],
            r"C:\Test App\fliqw.exe",
            &en(),
            &Config::default(),
        );
        let snapshot = values
            .iter()
            .map(|(path, name, value)| match value {
                Value::Text(text) => format!("{path}|{name}|{text}"),
                Value::Dword(number) => format!("{path}|{name}|DWORD:{number:#x}"),
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            snapshot,
            include_str!("../../tests/webp.snapshot")
                .replace("\r\n", "\n")
                .trim_end()
        );
    }

    #[test]
    fn turkish_registry_labels() {
        let menu = load(EMBEDDED).unwrap();
        let exe = r"C:\Test App\fliqw.exe";
        let values = entries(
            "webp",
            &menu["webp"],
            exe,
            &Translator::new("tr"),
            &Config::default(),
        );
        let labels: Vec<_> = values
            .iter()
            .filter(|(path, name, _)| *name == "MUIVerb" && path.contains(r"\fliQ\shell\"))
            .map(|(_, _, value)| text(value))
            .collect();
        assert_eq!(
            labels,
            [
                "PNG biçimine dönüştür",
                "JPG biçimine dönüştür",
                "GIF biçimine dönüştür",
                "ICO biçimine dönüştür",
                "PDF biçimine dönüştür",
                "Sıkıştır",
                "Boyutlandır (1920 × 1080)",
                "Boyutlandır…",
                "Hedef boyuta sıkıştır (1 MB)",
                "Konum ve meta verileri kaldır",
                "PDF olarak birleştir",
                "Metni çıkar",
                "Özel ayarla…",
            ]
        );
        // Commands and key names stay language independent.
        assert!(values
            .iter()
            .any(|(path, _, value)| path.ends_with(r"11_combine-pdf\command")
                && text(value) == r#""C:\Test App\fliqw.exe" combine-pdf "%1""#));
    }

    #[test]
    fn adapted_menu_changes_order_not_commands() {
        let mut menu = load(EMBEDDED).unwrap()["webp"].clone();
        menu.targets.retain(|t| t.extension() != "gif");
        menu.targets.rotate_right(1);
        let values = entries("webp", &menu, "fliqw.exe", &en(), &Config::default());
        assert!(values
            .iter()
            .any(|(path, name, value)| path.ends_with(r"\01_pdf")
                && *name == "MUIVerb"
                && text(value) == "Convert to PDF"));
        assert!(values
            .iter()
            .any(|(path, name, _)| path.ends_with(r"\05_compress") && *name == "CommandFlags"));
        assert!(!values.iter().any(|(path, _, _)| path.contains("_gif")));
    }

    #[test]
    fn alias_commands_use_the_same_targets_in_order() {
        let menu = load(EMBEDDED).unwrap();
        let exe = r"C:\Masaüstü\Test App\fliqw.exe";
        for (alias, source) in [
            ("jfif", "jpg"),
            ("jpeg", "jpg"),
            ("tif", "tiff"),
            ("heif", "heic"),
        ] {
            let alias_values = entries(alias, &menu[alias], exe, &en(), &Config::default());
            let expected = entries(source, &menu[source], exe, &en(), &Config::default());
            assert_eq!(alias_values.len(), expected.len());
            for ((path, name, value), (original, expected_name, expected_value)) in
                alias_values.into_iter().zip(expected)
            {
                assert_eq!(path, original.replacen(&root(source), &root(alias), 1));
                assert_eq!((name, value), (expected_name, expected_value));
            }
        }
    }
}
