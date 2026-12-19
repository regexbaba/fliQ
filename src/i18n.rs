//! Fluent translations for menu labels and the settings window.

use crate::convert::Action;
use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use std::collections::BTreeMap;
use unic_langid::LanguageIdentifier;

pub const SUPPORTED_LOCALES: &[&str] = &["en", "tr"];

const EN: &str = include_str!("../assets/locales/en/main.ftl");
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

fn source(locale: &str) -> &'static str {
    match locale {
        "tr" => TR,
        _ => EN,
    }
}

pub struct Translator {
    bundle: FluentBundle<FluentResource>,
    locale: &'static str,
}

impl Translator {
    pub fn new(locale: &str) -> Self {
        let locale = normalize_locale(locale);
        let language = locale.parse::<LanguageIdentifier>().unwrap_or_default();
        let mut bundle = FluentBundle::new(vec![language]);
        // Registry values, file names and desktop entries must not contain
        // invisible BiDi isolation marks around { $format }.
        bundle.set_use_isolating(false);
        let resource =
            FluentResource::try_new(source(locale).to_owned()).unwrap_or_else(|(res, _)| res);
        // Embedded resources define every id once, so no override error occurs.
        let _ = bundle.add_resource(resource);
        Self { bundle, locale }
    }

    pub fn locale(&self) -> &'static str {
        self.locale
    }

    fn format(&self, key: &str, args: Option<&FluentArgs>) -> String {
        let Some(pattern) = self.bundle.get_message(key).and_then(|m| m.value()) else {
            return key.to_owned();
        };
        let mut errors = Vec::new();
        self.bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned()
    }

    pub fn text(&self, key: &str) -> String {
        self.format(key, None)
    }

    pub fn convert_to(&self, target_display: &str) -> String {
        let mut args = FluentArgs::new();
        args.set("format", target_display);
        self.format("menu-convert-to", Some(&args))
    }

    pub fn action_label(&self, action: Action) -> String {
        self.text(match action {
            Action::Combine => "menu-combine",
            Action::Extract => "menu-extract",
            Action::CompressVideo => "menu-compress-video",
            Action::Profile => "ui-profiles",
            Action::FitVideo => "menu-fit-video",
            Action::MergePdf => "menu-merge-pdf",
            Action::SplitPdf => "menu-split-pdf",
            Action::ExtractPages => "menu-extract-pages",
            Action::Compress => "menu-compress",
            Action::Resize => "menu-resize",
            Action::FitSize => "menu-fit-size",
            Action::Strip => "menu-strip",
        })
    }

    /// Every `ui-*` message translated for the active locale.
    pub fn ui_strings(&self) -> BTreeMap<String, String> {
        EN.lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, _)| key.trim())
            .filter(|key| key.starts_with("ui-"))
            .map(|key| (key.to_owned(), self.text(key)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isolated(text: &str) -> bool {
        text.contains(['\u{2068}', '\u{2069}'])
    }

    #[test]
    fn normalizes_locales() {
        for code in ["tr", "tr-TR", "tr_TR", "TR", " tr-tr "] {
            assert_eq!(normalize_locale(code), "tr", "{code}");
        }
        for code in ["en", "en-US", "de", "", "xx_YY", "turkish"] {
            assert_eq!(normalize_locale(code), "en", "{code}");
        }
        assert_eq!(SUPPORTED_LOCALES, ["en", "tr"]);
    }

    #[test]
    fn english_menu_labels() {
        let t = Translator::new("en");
        assert_eq!(t.locale(), "en");
        for (target, label) in [
            ("PNG", "Convert to PNG"),
            ("JPG", "Convert to JPG"),
            ("GIF", "Convert to GIF"),
            ("ICO", "Convert to ICO"),
        ] {
            assert_eq!(t.convert_to(target), label);
        }
        assert_eq!(t.action_label(Action::Compress), "Compress");
        assert_eq!(t.action_label(Action::Strip), "Remove location & metadata");
        assert_eq!(t.action_label(Action::Combine), "Combine into PDF");
        assert_eq!(t.action_label(Action::Extract), "Extract audio");
    }

    #[test]
    fn turkish_menu_labels() {
        let t = Translator::new("tr-TR");
        assert_eq!(t.locale(), "tr");
        assert_eq!(t.convert_to("PNG"), "PNG biçimine dönüştür");
        assert_eq!(t.action_label(Action::Compress), "Sıkıştır");
        assert_eq!(
            t.action_label(Action::Strip),
            "Konum ve meta verileri kaldır"
        );
        assert_eq!(t.action_label(Action::Combine), "PDF olarak birleştir");
        assert_eq!(t.action_label(Action::Extract), "Sesi ayıkla");
    }

    #[test]
    fn no_bidi_isolation_marks() {
        for locale in SUPPORTED_LOCALES {
            let t = Translator::new(locale);
            assert!(!isolated(&t.convert_to("WEBP")), "{locale}");
            for value in t.ui_strings().values() {
                assert!(!isolated(value), "{locale}: {value}");
            }
        }
    }

    #[test]
    fn unknown_locale_falls_back_to_english() {
        let t = Translator::new("fr-FR");
        assert_eq!(t.locale(), "en");
        assert_eq!(t.convert_to("PDF"), "Convert to PDF");
        assert_eq!(t.text("no-such-key"), "no-such-key");
    }

    #[test]
    fn ui_strings_cover_both_locales() {
        let en = Translator::new("en").ui_strings();
        let tr = Translator::new("tr").ui_strings();
        assert_eq!(tr["ui-no-matches"], "Eşleşen uzantı yok");
        assert_eq!(tr["ui-action-compress"], "Sıkıştır");
        assert_eq!(en["ui-action-compress"], "Compress");
        assert_eq!(en.keys().collect::<Vec<_>>(), tr.keys().collect::<Vec<_>>());
        assert!(en.values().all(|v| !v.is_empty()));
        assert!(tr.iter().all(|(k, v)| !v.is_empty() && v != k));
        assert_eq!(en["ui-title"], "fliQ Settings");
        assert_eq!(tr["ui-title"], "fliQ Ayarları");
        assert_eq!(tr["ui-usage-cleared"], "Yerel kullanım geçmişi temizlendi");
        assert!(!en.contains_key("menu-compress"));
    }
}
