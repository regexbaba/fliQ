use super::{load, Menu, EMBEDDED};
use crate::{
    convert::Action,
    error::{FliqError, Result},
};
use std::{env, io::ErrorKind};
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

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

fn entries(ext: &str, menu: &Menu, exe: &str) -> Vec<Entry> {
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
            format!("Convert to {}", target.to_ascii_uppercase()),
            format!(r#""{exe}" convert "%1" --to {target}"#),
        )
    });
    let actions = menu.actions.iter().map(|action| {
        let (verb, label) = match action {
            Action::Compress => ("compress", "Compress"),
            Action::Strip => ("strip", "Remove location & metadata"),
        };
        (verb, label.to_owned(), format!(r#""{exe}" {verb} "%1""#))
    });
    for (index, (name, label, command)) in formats.chain(actions).enumerate() {
        let key = format!(r"{base}\shell\{:02}_{name}", index + 1);
        if index == menu.targets.len() {
            values.push((key.clone(), "CommandFlags", Dword(0x20)));
        }
        values.push((key.clone(), "MUIVerb", Text(label)));
        values.push((key.clone(), "MultiSelectModel", Text("Player".into())));
        values.push((format!(r"{key}\command"), "", Text(command)));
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
                let key = hkcu.create_subkey(key)?.0;
                match value {
                    Value::Text(text) => key.set_value(name, &text)?,
                    Value::Dword(number) => key.set_value(name, &number)?,
                }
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
    update_protocol(&hkcu, exe, register)?;
    refresh();
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_protocol_quotes_both_arguments() {
        assert_eq!(
            protocol_command(r"C:\Test App\fliqw.exe"),
            r#""C:\Test App\fliqw.exe" reveal "%1""#
        );
    }

    #[test]
    fn webp_registry_snapshot() {
        let menu = load(EMBEDDED).unwrap();
        let values = entries("webp", &menu["webp"], r"C:\Test App\fliqw.exe");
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
