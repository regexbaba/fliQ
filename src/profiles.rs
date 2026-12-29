//! Shared by the converter and Explorer DLL. Only validated IDs enter commands.
#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub format: String,
    pub width: u16,
    pub height: u16,
    pub quality: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_kb: Option<u32>,
}

pub fn valid(list: &[Profile]) -> bool {
    // Leave room for the existing verbs in Explorer's classic cascade.
    list.len() <= 4
        && list.iter().enumerate().all(|(i, p)| {
            p.id.strip_prefix("custom-").is_some_and(|s| {
                (1..=24).contains(&s.len())
                    && s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            }) && !p.name.trim().is_empty()
                && p.name.chars().count() <= 40
                && !p.name.chars().any(char::is_control)
                && matches!(p.format.as_str(), "jpg" | "webp" | "png")
                && p.width > 0
                && p.height > 0
                && (1..=100).contains(&p.quality)
                && p.limit_kb.is_none_or(|kb| (1..=1_000_000).contains(&kb))
                && !list[..i].iter().any(|q| {
                    q.id == p.id || q.name.trim().to_lowercase() == p.name.trim().to_lowercase()
                })
        })
}

// Keep the wire representation independent of the display language.
type Preset<'a> = (&'a str, &'a str, &'a str, u16, u16, u8);
pub const BUILTINS: [Preset<'static>; 3] = [
    ("web", "Web", "webp", 1920, u16::MAX, 80),
    ("email", "Email", "jpg", 1280, 1280, 75),
    ("social", "Social media", "jpg", 1080, 1350, 85),
];

pub fn all(custom: &[Profile]) -> impl Iterator<Item = Profile> + '_ {
    BUILTINS
        .into_iter()
        .map(|(id, name, format, width, height, quality)| Profile {
            id: id.into(),
            name: name.into(),
            format: format.into(),
            width,
            height,
            quality,
            limit_kb: None,
        })
        .chain(custom.iter().cloned())
}

pub fn label(p: &Profile, locale: &str) -> String {
    let prefix = if locale == "tr" { "Profil" } else { "Profile" };
    let name = match (locale, p.id.as_str()) {
        ("tr", "email") => "E-posta",
        ("tr", "social") => "Sosyal medya",
        _ => p.name.as_str(),
    };
    format!("{prefix} · {}", name.replace('&', "&&"))
}
