//! Finder Quick Actions: one Automator service bundle per menu command in
//! `~/Library/Services`, each running fliQ through a shell script.

use super::{extension_count, file_name, items, Item, Menu};
use crate::{
    error::{FliqError, Result},
    i18n::Translator,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

/// Present in every Info.plist fliQ writes, so unregistering never touches
/// Quick Actions created by the user or other apps.
const MARKER: &str = "<key>FliqManaged</key>\n\t<true/>";

/// Uniform Type Identifier for a menu extension.
pub(crate) fn uti(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "public.png",
        "jpg" | "jpeg" | "jfif" => "public.jpeg",
        "webp" => "org.webmproject.webp",
        "gif" => "com.compuserve.gif",
        "bmp" => "com.microsoft.bmp",
        "tiff" | "tif" => "public.tiff",
        "ico" => "com.microsoft.ico",
        "mp4" => "public.mpeg-4",
        "mov" => "com.apple.quicktime-movie",
        "mkv" => "org.matroska.mkv",
        "avi" => "public.avi",
        "webm" => "org.webmproject.webm",
        "wav" => "com.microsoft.waveform-audio",
        "flac" => "org.xiph.flac",
        "m4a" => "com.apple.m4a-audio",
        "ogg" => "org.xiph.ogg",
        "mp3" => "public.mp3",
        "md" => "net.daringfireball.markdown",
        "docx" => "org.openxmlformats.wordprocessingml.document",
        "odt" => "org.oasis-open.opendocument.text",
        "pptx" => "org.openxmlformats.presentationml.presentation",
        "xlsx" => "org.openxmlformats.spreadsheetml.sheet",
        "pdf" => "com.adobe.pdf",
        "csv" => "public.comma-separated-values-text",
        "svg" => "public.svg-image",
        "heic" => "public.heic",
        "heif" => "public.heif",
        "avif" => "public.avif",
        _ => return None,
    })
}

/// Escape XML text content.
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Quote one POSIX shell word; the result never expands anything.
pub(crate) fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// A stable UUID-shaped identifier so regenerated bundles stay identical.
fn uuid(seed: &str) -> String {
    let hex: String = Sha256::digest(seed.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02X}"))
        .collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The Run Shell Script body; Finder passes the selection as arguments.
fn command(exe: &str, item: &Item) -> String {
    let (verb, to) = item.args();
    let option = to.map(|t| format!(" --to {t}")).unwrap_or_default();
    format!("exec {} {verb}{option} -- \"$@\"", shell_quote(exe))
}

fn item_types(item: &Item) -> Vec<&'static str> {
    let mut types = Vec::new();
    for t in item.extensions.iter().filter_map(|ext| uti(ext)) {
        if !types.contains(&t) {
            types.push(t);
        }
    }
    types
}

fn info_plist(label: &str, utis: &[&str]) -> String {
    let mut types = String::new();
    for uti in utis {
        let _ = writeln!(types, "\t\t\t\t<string>{}</string>", xml(uti));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>FliqManaged</key>
	<true/>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>{label}</string>
			</dict>
			<key>NSMessage</key>
			<string>runWorkflowAsService</string>
			<key>NSRequiredContext</key>
			<dict>
				<key>NSApplicationIdentifier</key>
				<string>com.apple.finder</string>
			</dict>
			<key>NSSendFileTypes</key>
			<array>
{types}			</array>
		</dict>
	</array>
</dict>
</plist>
"#,
        label = xml(label),
    )
}

fn document(label: &str, command: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AMApplicationBuild</key>
	<string>523</string>
	<key>AMApplicationVersion</key>
	<string>2.10</string>
	<key>AMDocumentVersion</key>
	<string>2</string>
	<key>actions</key>
	<array>
		<dict>
			<key>action</key>
			<dict>
				<key>AMAccepts</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Optional</key>
					<true/>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.path</string>
					</array>
				</dict>
				<key>AMActionVersion</key>
				<string>2.0.3</string>
				<key>AMApplication</key>
				<array>
					<string>Automator</string>
				</array>
				<key>AMParameterProperties</key>
				<dict>
					<key>COMMAND_STRING</key>
					<dict/>
					<key>CheckedForUserDefaultShell</key>
					<dict/>
					<key>inputMethod</key>
					<dict/>
					<key>shell</key>
					<dict/>
					<key>source</key>
					<dict/>
				</dict>
				<key>AMProvides</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>ActionBundlePath</key>
				<string>/System/Library/Automator/Run Shell Script.action</string>
				<key>ActionName</key>
				<string>Run Shell Script</string>
				<key>ActionParameters</key>
				<dict>
					<key>COMMAND_STRING</key>
					<string>{command}</string>
					<key>CheckedForUserDefaultShell</key>
					<true/>
					<key>inputMethod</key>
					<integer>1</integer>
					<key>shell</key>
					<string>/bin/sh</string>
					<key>source</key>
					<string></string>
				</dict>
				<key>BundleIdentifier</key>
				<string>com.apple.RunShellScript</string>
				<key>CFBundleVersion</key>
				<string>2.0.3</string>
				<key>CanShowSelectedItemsWhenRun</key>
				<false/>
				<key>CanShowWhenRun</key>
				<true/>
				<key>Category</key>
				<array>
					<string>AMCategoryUtilities</string>
				</array>
				<key>Class Name</key>
				<string>RunShellScriptAction</string>
				<key>InputUUID</key>
				<string>{input}</string>
				<key>Keywords</key>
				<array>
					<string>Shell</string>
					<string>Script</string>
				</array>
				<key>OutputUUID</key>
				<string>{output}</string>
				<key>UUID</key>
				<string>{action}</string>
				<key>UnlocalizedApplications</key>
				<array>
					<string>Automator</string>
				</array>
			</dict>
		</dict>
	</array>
	<key>connectors</key>
	<dict/>
	<key>workflowMetaData</key>
	<dict>
		<key>AMWorkflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
		<key>serviceApplicationBundleID</key>
		<string>com.apple.finder</string>
		<key>serviceApplicationPath</key>
		<string>/System/Library/CoreServices/Finder.app</string>
		<key>serviceInputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>serviceOutputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>serviceProcessesInput</key>
		<integer>0</integer>
		<key>workflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
	</dict>
</dict>
</plist>
"#,
        command = xml(command),
        input = uuid(&format!("{label}/input")),
        output = uuid(&format!("{label}/output")),
        action = uuid(&format!("{label}/action")),
    )
}

/// Write one Quick Action per menu command, replacing earlier fliQ bundles.
/// Returns the number of extensions that show at least one command.
pub fn register_in(
    services_dir: &Path,
    exe: &Path,
    menu: &BTreeMap<String, Menu>,
    translator: &Translator,
) -> Result<usize> {
    let exe = exe
        .to_str()
        .filter(|e| !e.contains(['\n', '\r', '\0']))
        .ok_or(FliqError::InvalidExecutablePath)?;
    super::check_dirs(services_dir, services_dir)?;
    let mut plan = Vec::new();
    for item in items(menu) {
        let types = item_types(&item);
        if types.is_empty() {
            continue;
        }
        let label = item.label(translator);
        let bundle = services_dir.join(format!("fliQ - {}.workflow", file_name(&label)));
        match fs::symlink_metadata(&bundle) {
            Ok(_) if !owned_bundle(&bundle)? => return Err(FliqError::MenuConflict(bundle)),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        plan.push((
            bundle,
            info_plist(&label, &types),
            document(&label, &command(exe, &item)),
        ));
    }
    unregister_in(services_dir)?;
    if !plan.is_empty() {
        fs::create_dir_all(services_dir)?;
    }
    for (bundle, plist, workflow) in plan {
        fs::create_dir(&bundle)?;
        let contents = bundle.join("Contents");
        fs::create_dir(&contents)?;
        super::write_file(&contents.join("document.wflow"), &workflow, false)?;
        super::write_file(&contents.join("Info.plist"), &plist, false)?;
    }
    Ok(extension_count(menu))
}

// Skip modified bundles with extra resources, even when the original
// marker remains. Never traverse a symlink to another workflow.
fn owned_bundle(bundle: &Path) -> Result<bool> {
    if !bundle
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("fliQ - ") && n.ends_with(".workflow"))
        || !fs::symlink_metadata(bundle).is_ok_and(|m| m.is_dir())
    {
        return Ok(false);
    }
    let contents = bundle.join("Contents");
    if !fs::symlink_metadata(&contents).is_ok_and(|m| m.is_dir())
        || fs::read_dir(bundle)?.count() != 1
        || fs::read_dir(&contents)?.count() != 2
    {
        return Ok(false);
    }
    let plist = contents.join("Info.plist");
    let workflow = contents.join("document.wflow");
    if ![&plist, &workflow]
        .iter()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
    {
        return Ok(false);
    }
    Ok(fs::read_to_string(plist).is_ok_and(|t| t.contains(MARKER))
        && fs::read_to_string(workflow)
            .is_ok_and(|t| t.contains("com.apple.Automator.servicesMenu")))
}

/// Remove only intact fliQ workflows. Never recursively remove user content.
pub fn unregister_in(services_dir: &Path) -> Result<usize> {
    super::check_dirs(services_dir, services_dir)?;
    let entries = match fs::read_dir(services_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e.into()),
    };
    let mut count = 0;
    for entry in entries {
        let path = entry?.path();
        if owned_bundle(&path)? {
            let contents = path.join("Contents");
            fs::remove_file(contents.join("document.wflow"))?;
            fs::remove_file(contents.join("Info.plist"))?;
            fs::remove_dir(contents)?;
            fs::remove_dir(path)?;
            count += 1;
        }
    }
    Ok(count)
}

fn services_dir() -> Result<PathBuf> {
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join("Library").join("Services"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set").into())
}

#[cfg(target_os = "macos")]
pub(super) fn refresh_installed(
    exe: &Path,
    tr: &Translator,
    base: &super::Menus,
    old: &super::Menus,
    new: &super::Menus,
) -> Result<()> {
    if refresh_in(&services_dir()?, exe, tr, base, old, new)? {
        rescan();
    }
    Ok(())
}

fn refresh_in(
    services: &Path,
    exe: &Path,
    tr: &Translator,
    base: &super::Menus,
    old: &super::Menus,
    new: &super::Menus,
) -> Result<bool> {
    let exe = exe.to_str().ok_or(FliqError::InvalidExecutablePath)?;
    super::check_dirs(services, services)?;
    let before = super::promoted(base, old);
    let after = super::promoted(base, new);
    let mut changed = false;
    for item in items(base) {
        let previous = super::ranked_label(&item, tr, &before);
        let next = super::ranked_label(&item, tr, &after);
        if previous == next {
            continue;
        }
        let label = item.label(tr);
        let bundle = services.join(format!("fliQ - {}.workflow", file_name(&label)));
        if !owned_bundle(&bundle)? {
            continue;
        }
        let contents = bundle.join("Contents");
        // Keep the workflow identity stable. Only change the displayed service name.
        if !fs::read(contents.join("document.wflow"))
            .is_ok_and(|bytes| bytes == document(&label, &command(exe, &item)).as_bytes())
        {
            continue;
        }
        let types = item_types(&item);
        changed |= super::replace_generated(
            &contents.join("Info.plist"),
            &info_plist(&previous, &types),
            &info_plist(&next, &types),
        )?;
    }
    Ok(changed)
}

/// Install or remove the Quick Actions for the current user.
pub fn update(register: bool) -> Result<usize> {
    let services = services_dir()?;
    let count = if register {
        let exe = super::registration_program()?;
        let config = crate::config::Config::load();
        let translator = Translator::new(&config.language);
        let base = super::effective_menu(&config, &crate::usage::Usage::default())?;
        let menu = super::effective_menu(&config, &crate::usage::Usage::load())?;
        let count = register_in(&services, &exe, &base, &translator)?;
        refresh_in(&services, &exe, &translator, &base, &base, &menu)?;
        count
    } else {
        unregister_in(&services)?
    };
    rescan();
    Ok(count)
}

fn rescan() {
    if cfg!(target_os = "macos") {
        // Ask the pasteboard server to rescan services; harmless if it fails.
        let _ = std::process::Command::new("/System/Library/CoreServices/pbs")
            .arg("-flush")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{convert::Operation, formats::Format, shell::default_menu_with_aliases};

    const EXE: &str = r#"/Applications/R&D "Tools"/fliQ's.app/fliq"#;

    #[test]
    fn adaptive_service_label_respects_owner_and_reset() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let base = default_menu_with_aliases().unwrap();
        let mut adapted = base.clone();
        adapted.get_mut("webp").unwrap().targets.rotate_right(1);
        let tr = Translator::new("en");
        let exe = Path::new(EXE);
        assert!(!refresh_in(dir, exe, &tr, &base, &base, &adapted).unwrap());
        assert!(bundles(dir).is_empty());
        register_in(dir, exe, &base, &tr).unwrap();
        let plist = dir.join("fliQ - Convert to PDF.workflow/Contents/Info.plist");
        let original = fs::read(&plist).unwrap();
        assert!(!refresh_in(dir, Path::new("/other/fliq"), &tr, &base, &base, &adapted).unwrap());
        assert!(refresh_in(dir, exe, &tr, &base, &base, &adapted).unwrap());
        assert!(fs::read_to_string(&plist)
            .unwrap()
            .contains("01 - Convert to PDF"));
        assert!(refresh_in(dir, exe, &tr, &base, &adapted, &base).unwrap());
        assert_eq!(fs::read(&plist).unwrap(), original);
        fs::write(&plist, "custom").unwrap();
        assert!(!refresh_in(dir, exe, &tr, &base, &base, &adapted).unwrap());
        assert_eq!(fs::read_to_string(&plist).unwrap(), "custom");
    }

    fn bundles(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("fliQ - "))
            .collect();
        names.sort();
        names
    }

    fn balanced(xml: &str) {
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(xml.trim_end().ends_with("</plist>"));
        for tag in ["dict", "array", "plist"] {
            assert_eq!(
                xml.matches(&format!("<{tag}>")).count() + xml.matches(&format!("<{tag} ")).count(),
                xml.matches(&format!("</{tag}>")).count(),
                "{tag}"
            );
        }
        // Every ampersand starts an entity.
        for (i, _) in xml.match_indices('&') {
            let rest = &xml[i..];
            assert!(
                ["&amp;", "&lt;", "&gt;"]
                    .iter()
                    .any(|e| rest.starts_with(e)),
                "{rest}"
            );
        }
    }

    fn register(dir: &Path, locale: &str) -> usize {
        let menu = default_menu_with_aliases().unwrap();
        register_in(dir, Path::new(EXE), &menu, &Translator::new(locale)).unwrap()
    }

    #[test]
    fn preserves_foreign_and_extended_workflows() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let bundle = root.join("fliQ - Convert to PNG.workflow");
        for registered in [false, true] {
            if registered {
                register(root, "en");
            } else {
                fs::create_dir(&bundle).unwrap();
            }
            let custom = bundle.join("user.txt");
            fs::write(&custom, "private").unwrap();
            assert!(
                matches!(register_in(root,Path::new(EXE),&default_menu_with_aliases().unwrap(),&Translator::new("en")),Err(FliqError::MenuConflict(p)) if p==bundle)
            );
            unregister_in(root).unwrap();
            assert_eq!(fs::read_to_string(&custom).unwrap(), "private");
            fs::remove_file(custom).unwrap();
            if !registered {
                fs::remove_dir(&bundle).unwrap();
            }
        }
    }

    #[test]
    fn writes_one_quick_action_per_command() {
        let dir = tempfile::tempdir().unwrap();
        let menu = default_menu_with_aliases().unwrap();
        assert_eq!(register(dir.path(), "en"), 19);
        assert_eq!(bundles(dir.path()).len(), items(&menu).len());
        let contents = dir.path().join("fliQ - Convert to PNG.workflow/Contents");
        let info = fs::read_to_string(contents.join("Info.plist")).unwrap();
        let doc = fs::read_to_string(contents.join("document.wflow")).unwrap();
        balanced(&info);
        balanced(&doc);
        assert!(info.contains(MARKER));
        assert!(info.contains("<string>Convert to PNG</string>"));
        for uti in ["org.webmproject.webp", "com.adobe.pdf"] {
            assert!(info.contains(&format!("<string>{uti}</string>")), "{uti}");
        }
        assert!(!info.contains("<string>public.png</string>"));
        assert!(doc.contains("<string>com.apple.Automator.servicesMenu</string>"));
        assert!(doc.contains("<key>AMWorkflowTypeIdentifier</key>"));
        assert!(doc.contains("<string>/System/Library/Automator/Run Shell Script.action</string>"));
        // The second inputMethod key is the parameter value: 1 = as arguments.
        let input_method = doc.split("<key>inputMethod</key>").nth(2).unwrap();
        assert!(input_method
            .trim_start()
            .starts_with("<integer>1</integer>"));
        assert!(doc.contains(
            r#"<string>exec '/Applications/R&amp;D "Tools"/fliQ'\''s.app/fliq' convert --to png -- "$@"</string>"#
        ));
        let compress = fs::read_to_string(
            dir.path()
                .join("fliQ - Compress.workflow/Contents/Info.plist"),
        )
        .unwrap();
        assert_eq!(compress.matches("<string>public.jpeg</string>").count(), 1);
        assert!(compress.contains("<string>org.webmproject.webp</string>"));
        assert!(!compress.contains("public.mpeg-4"));
        let combine = fs::read_to_string(
            dir.path()
                .join("fliQ - Combine into PDF.workflow/Contents/document.wflow"),
        )
        .unwrap();
        assert!(combine.contains(r#"combine-pdf -- "$@"</string>"#));
        let to_pdf = fs::read_to_string(
            dir.path()
                .join("fliQ - Convert to PDF.workflow/Contents/Info.plist"),
        )
        .unwrap();
        for uti in [
            "com.microsoft.bmp",
            "com.compuserve.gif",
            "public.jpeg",
            "public.png",
            "public.tiff",
            "org.webmproject.webp",
        ] {
            assert!(to_pdf.contains(&format!("<string>{uti}</string>")), "{uti}");
        }
        for excluded in ["com.microsoft.ico", "public.heic", "public.heif"] {
            assert!(
                !to_pdf.contains(&format!("<string>{excluded}</string>")),
                "{excluded}"
            );
        }
        // Regeneration is byte-for-byte stable.
        register(dir.path(), "en");
        assert_eq!(
            fs::read_to_string(contents.join("document.wflow")).unwrap(),
            doc
        );
    }

    #[test]
    fn shell_quoting_survives_spaces_and_quotes() {
        assert_eq!(shell_quote("/a b/c"), "'/a b/c'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
        assert_eq!(shell_quote("$(rm -rf /)"), "'$(rm -rf /)'");
        let item = Item {
            operation: Operation::Convert(Format::Jpeg),
            extensions: vec!["png".into()],
        };
        assert_eq!(
            command("/x y/fliq", &item),
            r#"exec '/x y/fliq' convert --to jpg -- "$@""#
        );
        assert_eq!(uuid("a").len(), 36);
        assert_ne!(uuid("a"), uuid("b"));
    }

    #[test]
    fn turkish_bundle_names() {
        let dir = tempfile::tempdir().unwrap();
        register(dir.path(), "tr");
        let names = bundles(dir.path());
        for name in [
            "fliQ - PNG biçimine dönüştür.workflow",
            "fliQ - Sıkıştır.workflow",
            "fliQ - Konum ve meta verileri kaldır.workflow",
            "fliQ - PDF olarak birleştir.workflow",
        ] {
            assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
        }
        let info = fs::read_to_string(
            dir.path()
                .join("fliQ - Sıkıştır.workflow/Contents/Info.plist"),
        )
        .unwrap();
        assert!(info.contains("<string>Sıkıştır</string>"));
        // Switching language replaces the old bundles instead of adding more.
        register(dir.path(), "en");
        let names = bundles(dir.path());
        assert!(names.iter().all(|n| !n.contains("biçimine")));
        assert_eq!(
            names.len(),
            items(&default_menu_with_aliases().unwrap()).len()
        );
    }

    #[test]
    fn unregister_keeps_unrelated_workflows() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("Resize Images.workflow/Contents");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("Info.plist"), "<plist><dict/></plist>").unwrap();
        let fake = dir.path().join("fliQ - Mine.workflow");
        fs::create_dir_all(&fake).unwrap();
        fs::write(dir.path().join("notes.txt"), "keep").unwrap();
        register(dir.path(), "en");
        let ours = items(&default_menu_with_aliases().unwrap()).len();
        assert_eq!(unregister_in(dir.path()).unwrap(), ours);
        assert!(other.join("Info.plist").exists());
        assert!(fake.exists());
        assert!(dir.path().join("notes.txt").exists());
        assert_eq!(unregister_in(dir.path()).unwrap(), 0);
        assert_eq!(unregister_in(&dir.path().join("missing")).unwrap(), 0);
    }

    #[test]
    fn utis_cover_every_menu_extension() {
        for ext in default_menu_with_aliases().unwrap().keys() {
            assert!(uti(ext).is_some(), "{ext}");
        }
        assert_eq!(uti("txt"), None);
    }
}
