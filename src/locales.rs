//! Shared by the application and the Explorer extension.
use fluent_bundle::{concurrent::FluentBundle, FluentArgs, FluentResource};
use std::sync::OnceLock;
use unic_langid::LanguageIdentifier;

pub const EN: &str = include_str!("../assets/locales/en/main.ftl");
const TR: &str = include_str!("../assets/locales/tr/main.ftl");

/// Map a user or system locale code to a supported locale, defaulting to English.
pub fn normalize_locale(code: &str) -> &'static str {
    let language = code.trim().split(['-', '_']).next().unwrap_or_default();
    if language.eq_ignore_ascii_case("tr") {
        "tr"
    } else {
        "en"
    }
}

pub fn source(locale: &str) -> &'static str {
    if locale == "tr" {
        TR
    } else {
        EN
    }
}

/// A decimal size as people write it: 500 KB, 25 MB, 1.5 MB or 1,5 MB.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn size(locale: &str, kb: u32) -> String {
    if kb < 1000 {
        return format!("{kb} KB");
    }
    let mb = (f64::from(kb) / 1000.0).to_string();
    if locale == "tr" {
        format!("{} MB", mb.replace('.', ","))
    } else {
        format!("{mb} MB")
    }
}

/// Menu entries that depend on a saved limit show it, so nobody has to guess.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn with_value(label: &str, value: &str) -> String {
    // A long page list would push the other entries off the screen.
    if value.is_empty() || value.chars().count() > 24 {
        return label.to_owned();
    }
    format!("{label} ({value})")
}

// Menu enumeration asks for each title separately. Parse each language once.
pub fn format(locale: &str, key: &str, args: Option<&FluentArgs>) -> String {
    static ENGLISH: OnceLock<FluentBundle<FluentResource>> = OnceLock::new();
    static TURKISH: OnceLock<FluentBundle<FluentResource>> = OnceLock::new();
    let cache = if locale == "tr" { &TURKISH } else { &ENGLISH };
    let bundle = cache.get_or_init(|| {
        let language = locale.parse::<LanguageIdentifier>().unwrap_or_default();
        let mut bundle = FluentBundle::new_concurrent(vec![language]);
        // Shell labels must not contain invisible isolation marks.
        bundle.set_use_isolating(false);
        let resource =
            FluentResource::try_new(source(locale).to_owned()).unwrap_or_else(|(res, _)| res);
        let _ = bundle.add_resource(resource);
        bundle
    });
    let Some(pattern) = bundle.get_message(key).and_then(|m| m.value()) else {
        return key.to_owned();
    };
    bundle
        .format_pattern(pattern, args, &mut Vec::new())
        .into_owned()
}
