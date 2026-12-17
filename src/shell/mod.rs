#[cfg(windows)]
pub(crate) mod registry;

use crate::{
    convert::Action,
    error::{FliqError, Result},
    formats::Format,
};
use serde::Deserialize;
use std::collections::BTreeMap;

const EMBEDDED: &str = include_str!("../../assets/formats.json");

#[derive(Deserialize)]
struct ConversionMap {
    version: u32,
    map: BTreeMap<String, Menu>,
    aliases: BTreeMap<String, String>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
struct Menu {
    targets: Vec<Format>,
    actions: Vec<Action>,
}

fn load(json: &str) -> Result<BTreeMap<String, Menu>> {
    let spec: ConversionMap = serde_json::from_str(json)?;
    if spec.version != 2 || spec.map.is_empty() {
        return Err(FliqError::InvalidMap(
            "expected a nonempty version 2 map".into(),
        ));
    }
    let mut menu = spec.map;
    for (ext, entry) in &menu {
        let source = Format::from_extension_str(ext)
            .filter(|f| f.extension() == ext)
            .ok_or_else(|| FliqError::InvalidMap(format!("invalid source {ext}")))?;
        if entry.targets.is_empty()
            || entry.targets.contains(&source)
            || entry
                .targets
                .iter()
                .enumerate()
                .any(|(i, target)| entry.targets[..i].contains(target))
        {
            return Err(FliqError::InvalidMap(format!("invalid targets for {ext}")));
        }
        if (!entry.actions.is_empty()
            && !matches!(source, Format::Jpeg | Format::Webp | Format::Png))
            || entry
                .actions
                .iter()
                .enumerate()
                .any(|(i, action)| entry.actions[..i].contains(action))
        {
            return Err(FliqError::InvalidMap(format!("invalid actions for {ext}")));
        }
    }
    for (alias, source) in spec.aliases {
        if alias.is_empty()
            || !alias
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            || menu.contains_key(&alias)
            || !menu.contains_key(&source)
            || Format::from_extension_str(&alias) != Format::from_extension_str(&source)
        {
            return Err(FliqError::InvalidMap(format!(
                "invalid alias {alias} for {source}"
            )));
        }
        menu.insert(alias, menu[&source].clone());
    }
    Ok(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_menu_and_aliases() {
        let menu = load(EMBEDDED).unwrap();
        assert_eq!(menu.len(), 10);
        for (ext, entry) in &menu {
            if matches!(ext.as_str(), "jpg" | "jpeg" | "jfif" | "png" | "webp") {
                assert_eq!(entry.actions, [Action::Compress, Action::Strip]);
            } else {
                assert!(entry.actions.is_empty());
            }
        }
        assert_eq!(menu["jpeg"], menu["jpg"]);
        assert_eq!(menu["jfif"], menu["jpg"]);
        assert_eq!(menu["tif"], menu["tiff"]);
        assert_eq!(
            menu["webp"].targets,
            [Format::Png, Format::Jpeg, Format::Gif, Format::Ico]
        );
    }

    #[test]
    fn rejects_unknown_targets_and_self_conversions() {
        for target in ["xyz", "jpeg", "jpg"] {
            let json = serde_json::json!({"version":2,"map":{"jpg":{"targets":[target],"actions":[]}},"aliases":{}});
            assert!(load(&json.to_string()).is_err());
        }
    }
}
