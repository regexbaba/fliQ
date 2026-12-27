//! Fluent translations for menu labels and the settings window.

use crate::convert::Action;
pub use crate::locales::normalize_locale;
use crate::locales::EN;
use fluent_bundle::{FluentArgs, FluentValue};
use std::collections::BTreeMap;

pub const SUPPORTED_LOCALES: &[&str] = &["en", "tr"];

pub struct Translator {
    locale: &'static str,
}

impl Default for Translator {
    fn default() -> Self {
        Self::new("en")
    }
}

impl Translator {
    pub fn new(locale: &str) -> Self {
        Self {
            locale: normalize_locale(locale),
        }
    }

    /// The language saved in Settings, for code that has no `Config` at hand.
    pub(crate) fn current() -> Self {
        Self::new(&crate::config::Config::load().language)
    }

    pub fn locale(&self) -> &'static str {
        self.locale
    }

    fn format(&self, key: &str, args: Option<&FluentArgs>) -> String {
        crate::locales::format(self.locale, key, args)
    }

    pub fn text(&self, key: &str) -> String {
        self.format(key, None)
    }

    pub(crate) fn fill(&self, key: &str, args: &[(&'static str, FluentValue)]) -> String {
        self.format(key, Some(&args.iter().cloned().collect()))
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
            Action::CompressPdf => "menu-compress-pdf",
            Action::LockPdf => "ui-custom-lock",
            Action::UnlockPdf => "ui-custom-unlock",
            Action::ExtractText => "menu-extract-text",
            Action::Custom => "menu-custom",
            Action::ResizeWindow => "menu-resize-window",
            Action::Aspect => "ui-custom-aspect",
        })
    }

    /// The action's label followed by the saved limit it will use.
    #[cfg(windows)]
    pub(crate) fn menu_label(&self, action: Action, config: &crate::config::Config) -> String {
        use crate::locales::{size, with_value};
        let value = match action {
            Action::Resize => config.resize.replace('x', " × "),
            Action::FitSize => size(self.locale, config.target_kb),
            Action::FitVideo => size(self.locale, config.video_target_kb),
            Action::ExtractPages => {
                self.fill("menu-pages", &[("pages", config.pdf_pages.as_str().into())])
            }
            _ => String::new(),
        };
        with_value(&self.action_label(action), &value)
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
    #[cfg(windows)]
    fn menu_labels_show_the_saved_limits() {
        let config = crate::config::Config {
            target_kb: 1500,
            video_target_kb: 25_000,
            resize: "50%".into(),
            pdf_pages: "3,1-2".into(),
            ..Default::default()
        };
        let labels = |locale| {
            let t = Translator::new(locale);
            [
                Action::FitSize,
                Action::FitVideo,
                Action::Resize,
                Action::ExtractPages,
                Action::Strip,
            ]
            .map(|action| t.menu_label(action, &config))
        };
        assert_eq!(
            labels("en"),
            [
                "Fit file size (1.5 MB)",
                "Fit video to size (25 MB)",
                "Resize (50%)",
                "Extract PDF pages (page 3,1-2)",
                "Remove location & metadata",
            ]
        );
        assert_eq!(labels("tr")[0], "Hedef boyuta sıkıştır (1,5 MB)");
        assert_eq!(labels("tr")[3], "PDF sayfalarını çıkar (sayfa 3,1-2)");
        assert_eq!(crate::locales::size("en", 999), "999 KB");
        assert_eq!(crate::locales::size("en", 1000), "1 MB");
        let long = "1,".repeat(20);
        assert_eq!(crate::locales::with_value("Label", &long), "Label");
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
    fn both_locales_define_the_same_messages() {
        let keys = |locale: &str| -> Vec<String> {
            crate::locales::source(locale)
                .lines()
                .filter(|line| line.starts_with(|c: char| c.is_ascii_lowercase()))
                .filter_map(|line| Some(line.split_once('=')?.0.trim().to_owned()))
                .collect()
        };
        assert_eq!(keys("en"), keys("tr"));
        for locale in SUPPORTED_LOCALES {
            let t = Translator::new(locale);
            for key in keys(locale) {
                // A message that Fluent cannot parse comes back as its own key.
                assert_ne!(t.fill(&key, &[("count", 1.into())]), key, "{locale}");
            }
        }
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
