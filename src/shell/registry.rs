use super::{load, EMBEDDED};
use crate::{
    error::{FliqError, Result},
    formats::Format,
};
use std::{env, io::ErrorKind};
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

fn root(ext: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\.{ext}\shell\fliQ")
}

type Entry = (String, &'static str, String);

fn entries(ext: &str, targets: &[Format], exe: &str) -> Vec<Entry> {
    let base = root(ext);
    let mut values = vec![
        (base.clone(), "MUIVerb", "fliQ".into()),
        (base.clone(), "Icon", format!("{exe},0")),
        (base.clone(), "SubCommands", String::new()),
    ];
    for (index, format) in targets.iter().enumerate() {
        let target = format.extension();
        let key = format!(r"{base}\shell\{:02}_{target}", index + 1);
        values.push((
            key.clone(),
            "MUIVerb",
            format!("Convert to {}", target.to_ascii_uppercase()),
        ));
        values.push((key.clone(), "MultiSelectModel", "Player".into()));
        values.push((
            format!(r"{key}\command"),
            "",
            format!(r#""{exe}" convert "%1" --to {target}"#),
        ));
    }
    values
}

fn refresh() {
    // SAFETY: An association change has no item pointers.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

pub(crate) fn update(register: bool) -> Result<usize> {
    let menu = load(EMBEDDED)?;
    let exe = env::current_exe()?.with_file_name("fliqw.exe");
    if register && !exe.is_file() {
        return Err(FliqError::MissingShellBinary(exe));
    }
    let exe = exe.to_str().ok_or(FliqError::InvalidExecutablePath)?;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut count = 0;
    for (ext, targets) in menu {
        let path = root(&ext);
        if register {
            for (key, name, value) in entries(&ext, &targets, exe) {
                hkcu.create_subkey(key)?.0.set_value(name, &value)?;
            }
        } else {
            match hkcu.open_subkey(&path) {
                Ok(key) => {
                    if key.get_value::<String, _>("MUIVerb")? != "fliQ"
                        || key.get_value::<String, _>("Icon")? != format!("{exe},0")
                    {
                        continue;
                    }
                }
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            }
            hkcu.delete_subkey_all(&path)?;
        }
        count += 1;
    }
    refresh();
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webp_registry_snapshot() {
        let menu = load(EMBEDDED).unwrap();
        let values = entries("webp", &menu["webp"], r"C:\Test App\fliqw.exe");
        let snapshot = values
            .iter()
            .map(|(path, name, value)| format!("{path}|{name}|{value}"))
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
    fn alias_commands_use_the_same_targets_in_order() {
        let menu = load(EMBEDDED).unwrap();
        let exe = r"C:\Masaüstü\Test App\fliqw.exe";
        for (alias, source) in [("jfif", "jpg"), ("jpeg", "jpg"), ("tif", "tiff")] {
            let alias_values = entries(alias, &menu[alias], exe);
            let expected = entries(source, &menu[source], exe);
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
