//! Prefilled GitHub bug reports. Only the versions shown in Settings are included.
use crate::updates;
use anyhow::Result;
use serde::Serialize;
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const FORM: &str = "https://github.com/regexbaba/fliQ/issues/new?template=bug_report.yml";

/// Everything a report adds to the form. Settings shows both values first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Details {
    version: String,
    windows: String,
}

/// Collect the values without reading settings, history or logs.
pub fn details() -> Details {
    let kind = if updates::installed_exe().is_ok() {
        "installer"
    } else {
        "portable"
    };
    Details {
        version: format!("{CURRENT} ({kind})"),
        windows: windows_version().unwrap_or_default(),
    }
}

/// Open the bug report form in the default browser. The user reviews and submits it.
pub fn open() -> Result<()> {
    updates::open_page(&form_url(&details()))
}

fn windows_version() -> Option<String> {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let build: String = key.get_value("CurrentBuild").ok()?;
    let release: String = key.get_value("DisplayVersion").unwrap_or_default();
    windows_label(&build, key.get_value("UBR").ok(), &release)
}

/// Windows 11 still reports the product name "Windows 10", so use the build.
fn windows_label(build: &str, revision: Option<u32>, release: &str) -> Option<String> {
    let number: u32 = build.parse().ok()?;
    let name = if number >= 22_000 { "11" } else { "10" };
    let mut label = format!("Windows {name}");
    if !release.is_empty() {
        label.push(' ');
        label.push_str(release);
    }
    label.push_str(&format!(" (build {number}"));
    if let Some(revision) = revision {
        label.push_str(&format!(".{revision}"));
    }
    label.push(')');
    Some(label)
}

/// Field names match the ids in .github/ISSUE_TEMPLATE/bug_report.yml.
/// GitHub can only prefill text fields, so the user picks the release channel.
fn form_url(details: &Details) -> String {
    let mut url = String::from(FORM);
    for (field, value) in [("version", &details.version), ("windows", &details.windows)] {
        if !value.is_empty() {
            url.push_str(&format!("&{field}={}", encode(value)));
        }
    }
    url
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_windows_by_build() {
        assert_eq!(
            windows_label("26100", Some(9711), "24H2").unwrap(),
            "Windows 11 24H2 (build 26100.9711)"
        );
        assert_eq!(
            windows_label("19045", None, "").unwrap(),
            "Windows 10 (build 19045)"
        );
        assert!(windows_label("unknown", Some(1), "24H2").is_none());
    }

    #[test]
    fn report_contains_only_the_visible_versions() {
        let details = details();
        assert!(details.version.starts_with(CURRENT));
        assert!(details.windows.starts_with("Windows 1"));
        let text = format!("{details:?}").to_lowercase();
        for name in ["USERNAME", "USERPROFILE", "COMPUTERNAME"] {
            if let Ok(value) = std::env::var(name) {
                assert!(!text.contains(&value.to_lowercase()), "{name}");
            }
        }
    }

    #[test]
    fn form_values_are_encoded_and_match_the_template() {
        let url = form_url(&Details {
            version: "1.0.0 (portable)".into(),
            windows: "a&b='c' %\u{131}".into(),
        });
        assert!(url.starts_with(FORM));
        assert!(url.contains("&version=1.0.0%20%28portable%29&"));
        assert!(url.ends_with("&windows=a%26b%3D%27c%27%20%25%C4%B1"));
        let template = include_str!("../.github/ISSUE_TEMPLATE/bug_report.yml");
        for field in ["version", "windows"] {
            let text_field = format!("- type: textarea\n    id: {field}\n");
            assert!(template.replace('\r', "").contains(&text_field), "{field}");
        }
        let empty = form_url(&Details {
            version: String::new(),
            windows: String::new(),
        });
        assert_eq!(empty, FORM);
    }
}
