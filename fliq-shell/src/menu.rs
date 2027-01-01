#[path = "../../src/profiles.rs"]
mod profiles;

#[path = "../../src/locales.rs"]
mod locales;
use fluent_bundle::FluentArgs;
use locales::normalize_locale;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const EMBEDDED_FORMATS: &str = include_str!("../../assets/formats.json");
const ADAPTIVE_THRESHOLD: u64 = 5;

static SPEC: OnceLock<Option<ParsedSpec>> = OnceLock::new();
#[cfg(test)]
static VERB_MAP: OnceLock<HashMap<String, Vec<Verb>>> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Verb {
    Profile(String, String),
    CompressVideo,
    FitVideo,
    MergePdf,
    SplitPdf,
    ExtractPages,
    CompressPdf,
    ExtractText,
    Custom,
    ResizeWindow,

    Convert(String),
    Compress,
    Resize,
    FitSize,
    Strip,
    Extract,
    Combine,
}

impl Verb {
    #[cfg(test)]
    pub(crate) fn title(&self) -> String {
        self.title_for("en")
    }

    pub(crate) fn title_for(&self, locale: &str) -> String {
        translate_verb(locale, self)
    }

    /// The title followed by the saved limit this entry will use.
    pub(crate) fn title_with(&self, locale: &str, config_dir: Option<&Path>) -> String {
        let title = self.title_for(locale);
        if !matches!(
            self,
            Self::Resize | Self::FitSize | Self::FitVideo | Self::ExtractPages
        ) {
            return title;
        }
        let prefs = config_dir.map(load_prefs).unwrap_or_default();
        let value = match self {
            Self::Resize => prefs.resize.replace('x', " × "),
            Self::FitSize => locales::size(locale, prefs.target_kb),
            Self::FitVideo => locales::size(locale, prefs.video_target_kb),
            _ => {
                let mut args = FluentArgs::new();
                args.set("pages", prefs.pdf_pages);
                locales::format(normalize_locale(locale), "menu-pages", Some(&args))
            }
        };
        locales::with_value(&title, &value)
    }

    pub(crate) fn args(&self, paths: &[PathBuf]) -> Vec<OsString> {
        match self {
            Self::Profile(id, _) => {
                let mut args = vec![OsString::from("profile"), "--id".into(), id.into()];
                args.extend(paths.iter().map(|p| p.as_os_str().to_owned()));
                args
            }
            Self::Convert(target) => {
                let mut args = Vec::with_capacity(paths.len() + 3);
                args.push(OsString::from("convert"));
                args.extend(paths.iter().map(|path| path.as_os_str().to_os_string()));
                args.push(OsString::from("--to"));
                args.push(OsString::from(target));
                args
            }
            Self::CompressVideo => action_args("compress-video", paths),
            Self::FitVideo => action_args("fit-video", paths),
            Self::MergePdf => action_args("merge-pdf", paths),
            Self::SplitPdf => action_args("split-pdf", paths),
            Self::ExtractPages => action_args("extract-pages", paths),
            Self::CompressPdf => action_args("compress-pdf", paths),
            Self::ExtractText => action_args("extract-text", paths),
            Self::Custom => action_args("custom", paths),
            Self::ResizeWindow => action_args("resize-window", paths),
            Self::Compress => action_args("compress", paths),
            Self::Resize => action_args("resize", paths),
            Self::FitSize => action_args("fit-size", paths),
            Self::Strip => action_args("strip", paths),
            Self::Combine => action_args("combine-pdf", paths),
            Self::Extract => action_args("extract-audio", paths),
        }
    }
}

fn action_args(subcommand: &str, paths: &[PathBuf]) -> Vec<OsString> {
    let mut args = Vec::with_capacity(paths.len() + 1);
    args.push(OsString::from(subcommand));
    args.extend(paths.iter().map(|path| path.as_os_str().to_os_string()));
    args
}

fn translate_verb(locale: &str, verb: &Verb) -> String {
    let (key, format_arg) = match verb {
        Verb::Profile(_, label) => return label.clone(),
        Verb::Convert(target) => ("menu-convert-to", Some(target.to_ascii_uppercase())),
        Verb::CompressVideo => ("menu-compress-video", None),
        Verb::FitVideo => ("menu-fit-video", None),
        Verb::MergePdf => ("menu-merge-pdf", None),
        Verb::SplitPdf => ("menu-split-pdf", None),
        Verb::ExtractPages => ("menu-extract-pages", None),
        Verb::CompressPdf => ("menu-compress-pdf", None),
        Verb::ExtractText => ("menu-extract-text", None),
        Verb::Custom => ("menu-custom", None),
        Verb::ResizeWindow => ("menu-resize-window", None),
        Verb::Compress => ("menu-compress", None),
        Verb::Resize => ("menu-resize", None),
        Verb::FitSize => ("menu-fit-size", None),
        Verb::Strip => ("menu-strip", None),
        Verb::Combine => ("menu-combine", None),
        Verb::Extract => ("menu-extract", None),
    };
    let args = format_arg.map(|target| {
        let mut args = FluentArgs::new();
        args.set("format", target);
        args
    });
    locales::format(normalize_locale(locale), key, args.as_ref())
}

#[derive(Deserialize)]
struct FormatSpec {
    version: u32,
    map: HashMap<String, FormatEntry>,
    #[serde(default)]
    aliases: HashMap<String, String>,
}

#[derive(Deserialize)]
struct FormatEntry {
    targets: Vec<String>,
    #[serde(default)]
    actions: Vec<Action>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Action {
    /// All image profiles. Only used in `hidden_actions`.
    Profile,
    #[serde(rename = "compress-video")]
    CompressVideo,
    #[serde(rename = "fit-video")]
    FitVideo,
    #[serde(rename = "merge-pdf")]
    MergePdf,
    #[serde(rename = "split-pdf")]
    SplitPdf,
    #[serde(rename = "extract-pages")]
    ExtractPages,
    #[serde(rename = "compress-pdf")]
    CompressPdf,
    #[serde(rename = "extract-text")]
    ExtractText,
    Custom,
    #[serde(rename = "resize-window")]
    ResizeWindow,

    Compress,
    Resize,
    #[serde(rename = "fit-size")]
    FitSize,
    Strip,
    #[serde(alias = "extract-audio")]
    Extract,
    #[serde(alias = "combine-pdf")]
    Combine,
}

impl Action {
    fn verb(self) -> Option<Verb> {
        Some(match self {
            Self::Profile => return None,
            Self::CompressVideo => Verb::CompressVideo,
            Self::FitVideo => Verb::FitVideo,
            Self::MergePdf => Verb::MergePdf,
            Self::SplitPdf => Verb::SplitPdf,
            Self::ExtractPages => Verb::ExtractPages,
            Self::CompressPdf => Verb::CompressPdf,
            Self::ExtractText => Verb::ExtractText,
            Self::Custom => Verb::Custom,
            Self::ResizeWindow => Verb::ResizeWindow,
            Self::Compress => Verb::Compress,
            Self::Resize => Verb::Resize,
            Self::FitSize => Verb::FitSize,
            Self::Strip => Verb::Strip,
            Self::Combine => Verb::Combine,
            Self::Extract => Verb::Extract,
        })
    }
}

struct CanonicalEntry {
    targets: Vec<String>,
    actions: Vec<Action>,
}

struct ParsedSpec {
    canonical: HashMap<String, CanonicalEntry>,
    aliases: HashMap<String, String>,
}

#[derive(Deserialize)]
#[serde(default)]
struct UserPrefs {
    profiles: Vec<profiles::Profile>,
    language: String,
    adaptive_ordering: bool,
    hidden_actions: Vec<Action>,
    formats: BTreeMap<String, Vec<String>>,
    resize: String,
    target_kb: u32,
    video_target_kb: u32,
    pdf_pages: String,
}

impl Default for UserPrefs {
    fn default() -> Self {
        Self {
            profiles: vec![],
            language: String::from("en"),
            adaptive_ordering: true,
            hidden_actions: vec![],
            formats: BTreeMap::new(),
            resize: String::from("1920x1080"),
            target_kb: 1000,
            video_target_kb: 25_000,
            pdf_pages: String::from("1"),
        }
    }
}

#[derive(Default, Deserialize)]
struct UsageCounts {
    #[serde(default)]
    counts: HashMap<String, HashMap<String, u64>>,
}

fn canonical_ext(ext: &str) -> String {
    match ext
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .as_str()
    {
        "jpeg" | "jfif" => String::from("jpg"),
        "tif" => String::from("tiff"),
        "heif" => String::from("heic"),
        other => other.to_owned(),
    }
}

fn parse_spec(json: &str) -> Option<ParsedSpec> {
    let spec: FormatSpec = serde_json::from_str(json).ok()?;
    if spec.version != 2 {
        return None;
    }

    let mut canonical = HashMap::with_capacity(spec.map.len());
    for (ext, entry) in spec.map {
        let mut targets = Vec::with_capacity(entry.targets.len());
        for target in entry.targets {
            let lower = target.to_ascii_lowercase();
            if !targets.contains(&lower) {
                targets.push(lower);
            }
        }
        let mut actions = Vec::with_capacity(entry.actions.len());
        for action in entry.actions {
            if !actions.contains(&action) {
                actions.push(action);
            }
        }
        canonical.insert(
            ext.to_ascii_lowercase(),
            CanonicalEntry { targets, actions },
        );
    }

    let mut aliases = HashMap::with_capacity(spec.aliases.len());
    for (alias, target) in spec.aliases {
        let alias = alias.to_ascii_lowercase();
        let target = target.to_ascii_lowercase();
        if !canonical.contains_key(&alias) && canonical.contains_key(&target) {
            aliases.insert(alias, target);
        }
    }

    Some(ParsedSpec { canonical, aliases })
}

fn build_map(
    spec: &ParsedSpec,
    prefs: Option<&UserPrefs>,
    usage: Option<&UsageCounts>,
) -> HashMap<String, Vec<Verb>> {
    let mut map = HashMap::with_capacity(spec.canonical.len() + spec.aliases.len());
    let adaptive = prefs.is_none_or(|p| p.adaptive_ordering);

    for (ext, entry) in &spec.canonical {
        let mut targets = if let Some(custom) = prefs.and_then(|p| p.formats.get(ext)) {
            let mut filtered = Vec::new();
            for t in custom {
                let norm = canonical_ext(t);
                if entry.targets.contains(&norm) && !filtered.contains(&norm) {
                    filtered.push(norm);
                }
            }
            filtered
        } else {
            entry.targets.clone()
        };

        if adaptive && targets.len() >= 2 {
            if let Some(counts) = usage.and_then(|u| u.counts.get(ext)) {
                let total = counts.values().fold(0u64, |sum, &n| sum.saturating_add(n));
                if total >= ADAPTIVE_THRESHOLD {
                    let mut best_idx = 0;
                    let mut best_count = 0;
                    for (index, target) in targets.iter().enumerate() {
                        let count = counts.get(target).copied().unwrap_or(0);
                        if count > best_count {
                            best_count = count;
                            best_idx = index;
                        }
                    }
                    if best_idx > 0 {
                        let top = targets.remove(best_idx);
                        targets.insert(0, top);
                    }
                }
            }
        }

        let mut verbs = Vec::with_capacity(targets.len() + entry.actions.len());
        for target in targets {
            verbs.push(Verb::Convert(target));
        }
        let hidden = prefs.map_or(&[][..], |p| &p.hidden_actions);
        let shown = entry.actions.iter().filter(|a| !hidden.contains(a));
        verbs.extend(shown.filter_map(|a| a.verb()));
        map.insert(ext.clone(), verbs);
    }

    for (alias, target) in &spec.aliases {
        if let Some(verbs) = map.get(target).cloned() {
            map.insert(alias.clone(), verbs);
        }
    }

    map
}

#[cfg(test)]
fn parse_map(json: &str) -> Option<HashMap<String, Vec<Verb>>> {
    let spec = parse_spec(json)?;
    Some(build_map(&spec, None, None))
}

fn embedded_spec() -> Option<&'static ParsedSpec> {
    SPEC.get_or_init(|| parse_spec(EMBEDDED_FORMATS)).as_ref()
}

#[cfg(test)]
fn verb_map() -> &'static HashMap<String, Vec<Verb>> {
    VERB_MAP.get_or_init(|| parse_map(EMBEDDED_FORMATS).unwrap_or_default())
}

fn lookup<'a>(map: &'a HashMap<String, Vec<Verb>>, path: &Path) -> Option<&'a [Verb]> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    map.get(&ext).map(Vec::as_slice)
}

fn common_with_map(map: &HashMap<String, Vec<Verb>>, paths: &[PathBuf]) -> Vec<Verb> {
    let Some((first, rest)) = paths.split_first() else {
        return Vec::new();
    };
    let Some(mut verbs) = lookup(map, first).map(|slice| slice.to_vec()) else {
        return Vec::new();
    };

    for path in rest {
        let Some(other) = lookup(map, path) else {
            return Vec::new();
        };
        verbs.retain(|verb| other.contains(verb));
        if verbs.is_empty() {
            return verbs;
        }
    }

    verbs
}

fn load_prefs(config_dir: &Path) -> UserPrefs {
    let Ok(raw) = fs::read_to_string(config_dir.join("config.toml")) else {
        return UserPrefs::default();
    };
    let Ok(table) = toml::from_str::<toml::Table>(raw.trim_start_matches('\u{feff}')) else {
        return UserPrefs::default();
    };
    let mut prefs = UserPrefs::default();
    if let Some(value) = table.get("profiles") {
        if let Ok(custom) = value.clone().try_into::<Vec<profiles::Profile>>() {
            if profiles::valid(&custom) {
                prefs.profiles = custom;
            }
        }
    }
    if let Some(lang) = table.get("language").and_then(toml::Value::as_str) {
        prefs.language = normalize_locale(lang).to_owned();
    }
    if let Some(adaptive) = table
        .get("adaptive_ordering")
        .and_then(toml::Value::as_bool)
    {
        prefs.adaptive_ordering = adaptive;
    }
    let text = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let number = |key: &str| {
        let value = table.get(key).and_then(toml::Value::as_integer);
        value.and_then(|n| u32::try_from(n).ok()).filter(|&n| n > 0)
    };
    if let Some(resize) = text("resize") {
        prefs.resize = resize.to_owned();
    }
    if let Some(pages) = text("pdf_pages") {
        prefs.pdf_pages = pages.to_owned();
    }
    if let Some(kb) = number("target_kb") {
        prefs.target_kb = kb;
    }
    if let Some(kb) = number("video_target_kb") {
        prefs.video_target_kb = kb;
    }
    if let Some(items) = table.get("hidden_actions").and_then(toml::Value::as_array) {
        let known = items.iter().filter_map(|item| item.clone().try_into().ok());
        prefs.hidden_actions = known.collect();
    }
    if let Some(formats) = table.get("formats").and_then(toml::Value::as_table) {
        for (ext, value) in formats {
            let Some(items) = value.as_array() else {
                continue;
            };
            let list: Vec<String> = items
                .iter()
                .filter_map(toml::Value::as_str)
                .map(canonical_ext)
                .collect();
            prefs.formats.insert(canonical_ext(ext), list);
        }
    }
    prefs
}

/// Profiles fit every picture that can be resized, even while the action itself
/// is hidden.
fn takes_profiles(spec: &ParsedSpec, path: &Path) -> bool {
    path.extension()
        .and_then(|ext| spec.canonical.get(&canonical_ext(ext.to_str()?)))
        .is_some_and(|entry| entry.actions.contains(&Action::Resize))
}

fn load_usage(config_dir: &Path) -> UsageCounts {
    fs::read(config_dir.join("usage.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub(crate) fn default_config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|p| !p.is_empty())
        .map(|base| PathBuf::from(base).join("fliQ"))
}

pub(crate) fn common_with_prefs(
    paths: &[PathBuf],
    config_dir: Option<&Path>,
) -> (Vec<Verb>, String) {
    let Some(spec) = embedded_spec() else {
        return (Vec::new(), String::from("en"));
    };
    let (prefs, usage) = match config_dir {
        Some(dir) => (load_prefs(dir), load_usage(dir)),
        None => (UserPrefs::default(), UsageCounts::default()),
    };
    let locale = normalize_locale(&prefs.language).to_owned();
    let map = build_map(spec, Some(&prefs), Some(&usage));
    let mut verbs = common_with_map(&map, paths);
    if paths.len() < 2 {
        verbs.retain(|v| !matches!(v, Verb::Combine | Verb::MergePdf));
    }
    if !paths.is_empty()
        && !prefs.hidden_actions.contains(&Action::Profile)
        && paths.iter().all(|path| takes_profiles(spec, path))
    {
        verbs.extend(profiles::all(&prefs.profiles).map(|p| {
            let label = profiles::label(&p, &locale);
            Verb::Profile(p.id, label)
        }));
    }
    (verbs, locale)
}

pub(crate) fn common_for_session(paths: &[PathBuf]) -> (Vec<Verb>, String) {
    let dir = default_config_dir();
    common_with_prefs(paths, dir.as_deref())
}

#[cfg(test)]
pub(crate) fn common(paths: &[PathBuf]) -> Vec<Verb> {
    common_with_prefs(paths, None).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().copied().map(OsString::from).collect()
    }

    #[test]
    fn embedded_map_is_cached_with_all_extensions_and_aliases() {
        let first = verb_map();
        let second = verb_map();
        assert!(std::ptr::eq(first, second));
        assert_eq!(first.len(), 31);
        assert_eq!(first.get("jpeg"), first.get("jpg"));
        assert_eq!(first.get("jfif"), first.get("jpg"));
        assert_eq!(first.get("tif"), first.get("tiff"));
    }

    #[test]
    fn custom_profiles_use_ids_for_multi_file_commands() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let paths = [PathBuf::from("a b.jpeg"), PathBuf::from("c.webp")];
        let config = r#"language="tr"
[[profiles]]
id="custom-abc"
name="A & B"
width=256
height=256
quality=80
format="png"
"#;
        fs::write(&path, config).unwrap();
        let (verbs, locale) = common_with_prefs(&paths, Some(dir.path()));
        let last = verbs.last().unwrap();
        assert_eq!(last.title_for(&locale), "Profil · A && B");
        assert_eq!(
            last.args(&paths),
            os(&["profile", "--id", "custom-abc", "a b.jpeg", "c.webp"])
        );
        fs::write(&path, config.replace("custom-abc", "custom-../x")).unwrap();
        assert_eq!(
            common_with_prefs(&paths, Some(dir.path())).0.len(),
            verbs.len() - 1
        );
    }

    #[test]
    fn hidden_actions_leave_the_menu_without_taking_the_profiles_along() {
        let dir = tempfile::tempdir().unwrap();
        let write = |text: &str| fs::write(dir.path().join("config.toml"), text).unwrap();
        let shown = |names: &[&str]| -> Vec<&'static str> {
            let paths: Vec<_> = names.iter().map(PathBuf::from).collect();
            let (verbs, _) = common_with_prefs(&paths, Some(dir.path()));
            let name = |verb: &Verb| match verb {
                Verb::Convert(_) => "convert",
                Verb::Profile(..) => "profile",
                Verb::Compress => "compress",
                Verb::FitSize => "fit-size",
                Verb::MergePdf => "merge-pdf",
                Verb::SplitPdf => "split-pdf",
                Verb::CompressPdf => "compress-pdf",
                Verb::ExtractText => "extract-text",
                Verb::Custom => "custom",
                Verb::ResizeWindow => "resize-window",
                other => panic!("{other:?} should be hidden"),
            };
            let mut names: Vec<_> = verbs.iter().map(name).collect();
            names.dedup();
            names
        };
        write(
            r#"hidden_actions = ["resize", "strip", "resize-window", "combine-pdf", "extract-pages", "extract-text", "compress-pdf", "later", 5]"#,
        );
        let photo = ["convert", "compress", "fit-size", "custom", "profile"];
        assert_eq!(shown(&["a.jpeg"]), photo);
        assert_eq!(shown(&["a.jpg", "b.PNG"]), photo);
        assert_eq!(shown(&["a.jpg", "b.gif"]), ["convert"]);
        assert_eq!(
            shown(&["a.pdf", "b.pdf"]),
            ["convert", "merge-pdf", "split-pdf", "custom"]
        );
        write("hidden_actions = [\"resize\", \"resize-window\", \"fit-size\", \"combine\", \"extract-text\", \"custom\"]\n[formats]\nheic = []\n");
        assert_eq!(shown(&["a.heic"]), ["profile"]);
        write(
            "hidden_actions = [\"resize\", \"resize-window\", \"fit-size\", \"combine\", \"extract-text\", \"custom\", \"profile\"]\n[formats]\nheic = []\n",
        );
        assert!(shown(&["a.heic"]).is_empty());
    }

    #[test]
    fn single_file_and_aliases_are_case_insensitive() {
        let jpg_verbs = vec![
            Verb::Convert("png".into()),
            Verb::Convert("webp".into()),
            Verb::Convert("ico".into()),
            Verb::Convert("pdf".into()),
            Verb::Compress,
            Verb::Resize,
            Verb::ResizeWindow,
            Verb::FitSize,
            Verb::Strip,
            Verb::ExtractText,
            Verb::Custom,
            Verb::Profile("web".into(), "Profile · Web".into()),
            Verb::Profile("email".into(), "Profile · Email".into()),
            Verb::Profile("social".into(), "Profile · Social media".into()),
        ];
        assert_eq!(common(&[PathBuf::from("photo.JPG")]), jpg_verbs);
        assert_eq!(common(&[PathBuf::from("photo.jpeg")]), jpg_verbs);
        assert_eq!(common(&[PathBuf::from("photo.JFIF")]), jpg_verbs);

        assert_eq!(
            common(&[PathBuf::from("scan.TIF")]),
            vec![
                Verb::Convert("png".into()),
                Verb::Convert("jpg".into()),
                Verb::Convert("webp".into()),
                Verb::Convert("pdf".into()),
                Verb::ExtractText,
                Verb::Custom,
            ]
        );
        assert_eq!(
            common(&[PathBuf::from("clip.MP4")]),
            vec![
                Verb::Convert("mp3".into()),
                Verb::Convert("gif".into()),
                Verb::Convert("webm".into()),
                Verb::Convert("mov".into()),
                Verb::Extract,
                Verb::CompressVideo,
                Verb::FitVideo,
                Verb::Custom,
            ]
        );
    }

    #[test]
    fn pdf_menu_groups_multiple_inputs_and_passes_arguments() {
        let files = [PathBuf::from("first file.pdf"), PathBuf::from("second.pdf")];
        assert_eq!(
            common(&files),
            vec![
                Verb::Convert("png".into()),
                Verb::Convert("jpg".into()),
                Verb::MergePdf,
                Verb::SplitPdf,
                Verb::ExtractPages,
                Verb::CompressPdf,
                Verb::ExtractText,
                Verb::Custom
            ]
        );
        assert_eq!(
            Verb::MergePdf.args(&files),
            os(&["merge-pdf", "first file.pdf", "second.pdf"])
        );
        assert_eq!(Verb::SplitPdf.title_for("tr"), "PDF dosyasını böl");
        assert_eq!(
            Verb::FitVideo.title_for("tr"),
            "Videoyu hedef boyuta sıkıştır"
        );
    }

    #[test]
    fn intersection_across_multiple_files() {
        assert_eq!(
            common(&[PathBuf::from("a.jpg"), PathBuf::from("b.png")]),
            vec![
                Verb::Convert("webp".into()),
                Verb::Convert("ico".into()),
                Verb::Convert("pdf".into()),
                Verb::Compress,
                Verb::Resize,
                Verb::ResizeWindow,
                Verb::FitSize,
                Verb::Strip,
                Verb::Combine,
                Verb::ExtractText,
                Verb::Custom,
                Verb::Profile("web".into(), "Profile · Web".into()),
                Verb::Profile("email".into(), "Profile · Email".into()),
                Verb::Profile("social".into(), "Profile · Social media".into()),
            ]
        );
        assert_eq!(
            common(&[PathBuf::from("a.webp"), PathBuf::from("b.png")]),
            vec![
                Verb::Convert("jpg".into()),
                Verb::Convert("ico".into()),
                Verb::Convert("pdf".into()),
                Verb::Compress,
                Verb::Resize,
                Verb::ResizeWindow,
                Verb::FitSize,
                Verb::Strip,
                Verb::Combine,
                Verb::ExtractText,
                Verb::Custom,
                Verb::Profile("web".into(), "Profile · Web".into()),
                Verb::Profile("email".into(), "Profile · Email".into()),
                Verb::Profile("social".into(), "Profile · Social media".into()),
            ]
        );
        assert_eq!(
            common(&[PathBuf::from("a.jpg"), PathBuf::from("b.heic")]),
            vec![
                Verb::Convert("png".into()),
                Verb::Convert("webp".into()),
                Verb::Convert("pdf".into()),
                Verb::Resize,
                Verb::ResizeWindow,
                Verb::FitSize,
                Verb::Combine,
                Verb::ExtractText,
                Verb::Custom,
                Verb::Profile("web".into(), "Profile · Web".into()),
                Verb::Profile("email".into(), "Profile · Email".into()),
                Verb::Profile("social".into(), "Profile · Social media".into()),
            ]
        );
        assert_eq!(
            common(&[PathBuf::from("a.mp4"), PathBuf::from("b.mov")]),
            vec![
                Verb::Extract,
                Verb::CompressVideo,
                Verb::FitVideo,
                Verb::Custom
            ]
        );
        assert_eq!(
            common(&[PathBuf::from("a.wav"), PathBuf::from("b.mp3")]),
            vec![Verb::Convert("m4a".into()), Verb::Convert("ogg".into())]
        );
        // Pictures and videos share only the window with the formats.
        assert_eq!(
            common(&[PathBuf::from("a.jpg"), PathBuf::from("b.mp4")]),
            vec![Verb::Custom]
        );
        assert!(common(&[PathBuf::from("a.jpg"), PathBuf::from("b.mp3")]).is_empty());
    }

    #[test]
    fn intersection_preserves_first_file_order() {
        let json = r#"{
            "version": 2,
            "map": {
                "a": { "targets": ["png", "jpg", "webp"], "actions": ["strip", "compress"] },
                "b": { "targets": ["webp", "png"], "actions": ["compress", "strip"] }
            },
            "aliases": { "alt": "b" }
        }"#;
        let map = parse_map(json).expect("valid test map");

        assert_eq!(
            common_with_map(&map, &[PathBuf::from("one.a"), PathBuf::from("two.ALT")]),
            vec![
                Verb::Convert("png".into()),
                Verb::Convert("webp".into()),
                Verb::Strip,
                Verb::Compress,
            ]
        );
        assert_eq!(
            common_with_map(&map, &[PathBuf::from("two.ALT"), PathBuf::from("one.a")]),
            vec![
                Verb::Convert("webp".into()),
                Verb::Convert("png".into()),
                Verb::Compress,
                Verb::Strip,
            ]
        );
    }

    #[test]
    fn unsupported_and_empty_inputs_return_empty() {
        assert!(common(&[]).is_empty());
        assert!(common(&[PathBuf::from("notes.txt")]).is_empty());
        assert!(common(&[PathBuf::from("README")]).is_empty());
        assert!(common(&[PathBuf::from(r"C:\folder.jpg\README")]).is_empty());
        assert!(common(&[PathBuf::from("a.jpg"), PathBuf::from("b.txt")]).is_empty());
        assert!(common(&[PathBuf::from("a.txt"), PathBuf::from("b.jpg")]).is_empty());
    }

    #[test]
    fn titles_match_explorer_labels() {
        assert_eq!(Verb::Convert("png".into()).title(), "Convert to PNG");
        assert_eq!(Verb::Convert("webp".into()).title(), "Convert to WEBP");
        assert_eq!(Verb::Compress.title(), "Compress");
        assert_eq!(Verb::Strip.title(), "Remove location & metadata");
        assert_eq!(Verb::Combine.title(), "Combine into PDF");
        assert_eq!(Verb::Extract.title(), "Extract audio");
    }

    #[test]
    fn args_pass_all_paths_in_one_command() {
        let paths = vec![
            PathBuf::from(r"C:\Photos\first image.jpg"),
            PathBuf::from(r"C:\Photos\second image.png"),
        ];

        assert_eq!(
            Verb::Convert("webp".into()).args(&paths),
            os(&[
                "convert",
                r"C:\Photos\first image.jpg",
                r"C:\Photos\second image.png",
                "--to",
                "webp",
            ])
        );
        assert_eq!(
            Verb::Compress.args(&paths),
            os(&[
                "compress",
                r"C:\Photos\first image.jpg",
                r"C:\Photos\second image.png",
            ])
        );
        assert_eq!(
            Verb::Strip.args(&paths),
            os(&[
                "strip",
                r"C:\Photos\first image.jpg",
                r"C:\Photos\second image.png",
            ])
        );
        assert_eq!(
            Verb::Extract.args(&paths),
            os(&[
                "extract-audio",
                r"C:\Photos\first image.jpg",
                r"C:\Photos\second image.png",
            ])
        );
    }

    #[test]
    fn documents_svg_heic_and_combine_verbs() {
        assert_eq!(
            common(&[PathBuf::from("notes.md")]),
            vec![
                Verb::Convert("html".into()),
                Verb::Convert("pdf".into()),
                Verb::Convert("docx".into()),
            ]
        );
        assert_eq!(
            common(&[PathBuf::from("report.docx")]),
            vec![Verb::Convert("pdf".into()), Verb::Convert("md".into())]
        );
        for file in ["draft.odt", "slides.pptx"] {
            assert_eq!(
                common(&[PathBuf::from(file)]),
                vec![Verb::Convert("pdf".into())]
            );
        }
        assert_eq!(
            common(&[PathBuf::from("budget.xlsx")]),
            vec![
                Verb::Convert("pdf".into()),
                Verb::Convert("csv".into()),
                Verb::Convert("json".into()),
            ]
        );
        assert_eq!(
            common(&[PathBuf::from("manual.pdf")]),
            vec![
                Verb::Convert("png".into()),
                Verb::Convert("jpg".into()),
                Verb::SplitPdf,
                Verb::ExtractPages,
                Verb::CompressPdf,
                Verb::ExtractText,
                Verb::Custom
            ]
        );
        assert_eq!(
            common(&[PathBuf::from("data.csv")]),
            vec![Verb::Convert("xlsx".into())]
        );

        let svg_single = vec![
            Verb::Convert("png".into()),
            Verb::Convert("jpg".into()),
            Verb::Convert("ico".into()),
            Verb::Convert("pdf".into()),
        ];
        assert_eq!(common(&[PathBuf::from("logo.svg")]), svg_single);
        let mut svg_multi = svg_single;
        svg_multi.push(Verb::Combine);
        assert_eq!(
            common(&[PathBuf::from("a.svg"), PathBuf::from("b.svg")]),
            svg_multi
        );

        let heic_single = vec![
            Verb::Convert("jpg".into()),
            Verb::Convert("png".into()),
            Verb::Convert("webp".into()),
            Verb::Convert("pdf".into()),
            Verb::Resize,
            Verb::ResizeWindow,
            Verb::FitSize,
            Verb::ExtractText,
            Verb::Custom,
            Verb::Profile("web".into(), "Profile · Web".into()),
            Verb::Profile("email".into(), "Profile · Email".into()),
            Verb::Profile("social".into(), "Profile · Social media".into()),
        ];
        assert_eq!(common(&[PathBuf::from("photo.heic")]), heic_single);
        assert_eq!(common(&[PathBuf::from("photo.HEIF")]), heic_single);
        let heic_multi = vec![
            Verb::Convert("jpg".into()),
            Verb::Convert("png".into()),
            Verb::Convert("webp".into()),
            Verb::Convert("pdf".into()),
            Verb::Resize,
            Verb::ResizeWindow,
            Verb::FitSize,
            Verb::Combine,
            Verb::ExtractText,
            Verb::Custom,
            Verb::Profile("web".into(), "Profile · Web".into()),
            Verb::Profile("email".into(), "Profile · Email".into()),
            Verb::Profile("social".into(), "Profile · Social media".into()),
        ];
        assert_eq!(
            common(&[PathBuf::from("a.heic"), PathBuf::from("b.heif")]),
            heic_multi
        );
        assert_eq!(
            common(&[PathBuf::from("icon.ico")]),
            vec![Verb::Convert("png".into())]
        );

        let mixed = vec![
            PathBuf::from("a.jpg"),
            PathBuf::from("b.svg"),
            PathBuf::from("c.heic"),
        ];
        let verbs = common(&mixed);
        assert_eq!(
            verbs,
            vec![
                Verb::Convert("png".into()),
                Verb::Convert("pdf".into()),
                Verb::Combine
            ]
        );
        assert_eq!(Verb::Combine.title(), "Combine into PDF");
        assert_eq!(
            Verb::Combine.args(&mixed),
            os(&["combine-pdf", "a.jpg", "b.svg", "c.heic"])
        );
    }

    #[test]
    fn titles_show_the_saved_limits() {
        let dir = tempfile::tempdir().unwrap();
        let title = |verb: Verb, locale: &str| verb.title_with(locale, Some(dir.path()));
        assert_eq!(title(Verb::FitSize, "en"), "Fit file size (1 MB)");
        assert_eq!(title(Verb::Resize, "en"), "Resize (1920 × 1080)");
        assert_eq!(title(Verb::Strip, "en"), "Remove location & metadata");
        fs::write(
            dir.path().join("config.toml"),
            "resize = \"50%\"\ntarget_kb = 1500\nvideo_target_kb = 500\npdf_pages = \"2-4\"\n",
        )
        .unwrap();
        assert_eq!(title(Verb::FitSize, "tr"), "Hedef boyuta sıkıştır (1,5 MB)");
        assert_eq!(title(Verb::Resize, "tr"), "Boyutlandır (50%)");
        assert_eq!(title(Verb::FitVideo, "en"), "Fit video to size (500 KB)");
        assert_eq!(
            title(Verb::ExtractPages, "en"),
            "Extract PDF pages (page 2-4)"
        );
    }

    #[test]
    fn custom_formats_adaptive_ordering_and_turkish_locale() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("config.toml"),
            "language = \"tr\"\nadaptive_ordering = true\n\n[formats]\nwebp = [\"ico\", \"png\", \"jpg\"]\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("usage.json"),
            r#"{"counts":{"webp":{"jpg":5,"png":1}}}"#,
        )
        .unwrap();

        let (verbs, locale) = common_with_prefs(&[PathBuf::from("pic.webp")], Some(dir.path()));
        assert_eq!(locale, "tr");
        assert_eq!(
            verbs,
            vec![
                Verb::Convert("jpg".into()),
                Verb::Convert("ico".into()),
                Verb::Convert("png".into()),
                Verb::Compress,
                Verb::Resize,
                Verb::ResizeWindow,
                Verb::FitSize,
                Verb::Strip,
                Verb::ExtractText,
                Verb::Custom,
                Verb::Profile("web".into(), "Profil · Web".into()),
                Verb::Profile("email".into(), "Profil · E-posta".into()),
                Verb::Profile("social".into(), "Profil · Sosyal medya".into()),
            ]
        );
        for (verb, expected) in [
            (Verb::Convert("png".into()), "PNG biçimine dönüştür"),
            (Verb::Compress, "Sıkıştır"),
            (Verb::Strip, "Konum ve meta verileri kaldır"),
            (Verb::Combine, "PDF olarak birleştir"),
            (Verb::Extract, "Sesi ayıkla"),
        ] {
            let label = verb.title_for(&locale);
            assert_eq!(label, expected);
            assert!(!label.contains(['\u{2068}', '\u{2069}']));
        }

        // Turning adaptive ordering off restores the user's explicit config order.
        fs::write(
            dir.path().join("config.toml"),
            "language = \"en\"\nadaptive_ordering = false\n\n[formats]\nwebp = [\"ico\", \"png\", \"jpg\"]\nheic = [\"jpg\"]\n",
        )
        .unwrap();
        let (verbs, locale) = common_with_prefs(&[PathBuf::from("pic.webp")], Some(dir.path()));
        assert_eq!(locale, "en");
        assert_eq!(
            verbs,
            vec![
                Verb::Convert("ico".into()),
                Verb::Convert("png".into()),
                Verb::Convert("jpg".into()),
                Verb::Compress,
                Verb::Resize,
                Verb::ResizeWindow,
                Verb::FitSize,
                Verb::Strip,
                Verb::ExtractText,
                Verb::Custom,
                Verb::Profile("web".into(), "Profile · Web".into()),
                Verb::Profile("email".into(), "Profile · Email".into()),
                Verb::Profile("social".into(), "Profile · Social media".into()),
            ]
        );
        let (heic_verbs, _) = common_with_prefs(&[PathBuf::from("photo.heic")], Some(dir.path()));
        assert_eq!(
            heic_verbs,
            vec![
                Verb::Convert("jpg".into()),
                Verb::Resize,
                Verb::ResizeWindow,
                Verb::FitSize,
                Verb::ExtractText,
                Verb::Custom,
                Verb::Profile("web".into(), "Profile · Web".into()),
                Verb::Profile("email".into(), "Profile · Email".into()),
                Verb::Profile("social".into(), "Profile · Social media".into()),
            ]
        );
    }
}
