#[cfg(windows)]
pub(crate) mod registry;

use crate::{
    error::{FliqError, Result},
    formats::Format,
};
use serde::Deserialize;
use std::collections::BTreeMap;

const EMBEDDED: &str = include_str!("../../assets/formats.json");

#[derive(Deserialize)]
struct ConversionMap {
    version: u32,
    map: BTreeMap<String, Vec<String>>,
    aliases: BTreeMap<String, String>,
}

fn load(json: &str) -> Result<BTreeMap<String, Vec<Format>>> {
    let spec: ConversionMap = serde_json::from_str(json)?;
    if spec.version != 1 || spec.map.is_empty() {
        return Err(FliqError::InvalidMap(
            "expected a nonempty version 1 map".into(),
        ));
    }
    let mut menu = BTreeMap::new();
    for (ext, targets) in spec.map {
        let source = Format::from_extension_str(&ext)
            .filter(|f| f.extension() == ext)
            .ok_or_else(|| FliqError::InvalidMap(format!("invalid source {ext}")))?;
        let mut formats = Vec::new();
        for name in targets {
            let target = Format::from_extension_str(&name)
                .ok_or_else(|| FliqError::InvalidMap(format!("unknown target {name}")))?;
            if source == target || formats.contains(&target) {
                return Err(FliqError::InvalidMap(format!(
                    "invalid conversion {ext} to {name}"
                )));
            }
            formats.push(target);
        }
        if formats.is_empty() {
            return Err(FliqError::InvalidMap(format!("no targets for {ext}")));
        }
        menu.insert(ext, formats);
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
        assert_eq!(menu["jpeg"], menu["jpg"]);
        assert_eq!(menu["jfif"], menu["jpg"]);
        assert_eq!(menu["tif"], menu["tiff"]);
        assert_eq!(
            menu["webp"],
            [Format::Png, Format::Jpeg, Format::Gif, Format::Ico]
        );
    }

    #[test]
    fn rejects_unknown_targets_and_self_conversions() {
        for target in ["xyz", "jpeg", "jpg"] {
            let json = format!(r#"{{"version":1,"map":{{"jpg":["{target}"]}},"aliases":{{}}}}"#);
            assert!(matches!(load(&json), Err(FliqError::InvalidMap(_))));
        }
    }
}
