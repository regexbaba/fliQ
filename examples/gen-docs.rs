//! Documentation task. Run with cargo run --example gen-docs.
use anyhow::{bail, ensure, Context, Result};
use fliq::formats::Format;
use serde::Deserialize;
use std::{collections::BTreeMap, env, fs};

#[derive(Deserialize)]
struct Map {
    map: BTreeMap<String, Source>,
    aliases: BTreeMap<String, String>,
}
#[derive(Deserialize)]
struct Source {
    targets: Vec<Format>,
    actions: Vec<String>,
}

fn render(readme: &str, data: &str) -> Result<String> {
    let formats: Map = serde_json::from_str(data)?;
    let (head, rest) = readme
        .split_once("<!-- formats:start -->")
        .context("missing formats:start")?;
    let (_, tail) = rest
        .split_once("<!-- formats:end -->")
        .context("missing formats:end")?;
    let mut table=String::from("| Input | Extensions | Explorer conversions | Other actions |\n| --- | --- | --- | --- |\n");
    for (ext, spec) in formats.map {
        let name = Format::from_extension_str(&ext)
            .context("unknown input format")?
            .display_name();
        let mut names = vec![format!(".{ext}")];
        for (alias, canonical) in &formats.aliases {
            if canonical == &ext {
                names.push(format!(".{alias}"));
            }
        }
        let targets = spec
            .targets
            .iter()
            .map(|t| t.display_name())
            .collect::<Vec<_>>()
            .join(", ");
        let mut actions = Vec::new();
        for action in spec.actions {
            actions.push(match action.as_str() {
                "combine" => "Combine into PDF",
                "extract" => "Extract audio",
                "strip" => "Remove metadata",
                "resize" => "Resize",
                "fit-size" => "Fit file size",
                "compress-video" => "Compress video",
                "fit-video" => "Fit video to size",
                "merge-pdf" => "Merge PDFs",
                "split-pdf" => "Split PDF",
                "extract-pages" => "Extract PDF pages",
                "compress" => "Compress",
                "compress-pdf" => "Compress PDF",
                "extract-text" => "Extract text",
                "custom" => "Custom",
                "resize-window" => "Resize window",
                _ => bail!("unknown action {action}"),
            });
        }
        if actions.is_empty() {
            actions.push("—");
        }
        table.push_str(&format!(
            "| {name} | {} | {targets} | {} |\n",
            names.join(", "),
            actions.join(", ")
        ));
    }
    Ok(format!(
        "{head}<!-- formats:start -->\n{table}<!-- formats:end -->{tail}"
    ))
}

fn main() -> Result<()> {
    let readme = fs::read_to_string("README.md")?.replace("\r\n", "\n");
    let updated = render(&readme, &fs::read_to_string("assets/formats.json")?)?;
    if env::args().any(|arg| arg == "--check") {
        ensure!(
            updated == readme,
            "Run cargo run --example gen-docs to refresh the README"
        );
    } else {
        fs::write("README.md", updated)?;
    }
    Ok(())
}

#[test]
fn generated_table_is_current() -> Result<()> {
    let doc = include_str!("../README.md").replace("\r\n", "\n");
    assert_eq!(render(&doc, include_str!("../assets/formats.json"))?, doc);
    Ok(())
}
