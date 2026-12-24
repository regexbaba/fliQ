//! Opt-in tests using real locally installed document converters.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn deep_folder(root: &Path) -> PathBuf {
    let mut folder = root.to_owned();
    while folder.to_string_lossy().chars().count() < 325 {
        folder.push("Çalışma Masası 123456789");
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn convert(root: &Path, file: &Path, target: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .env("APPDATA", root)
        .env("FLIQ_TEST_SESSION", "cli")
        .current_dir(root)
        .arg("convert")
        .arg(file)
        .args(["--to", target])
        .output()
        .unwrap();
    assert!(output.status.success(), "{file:?}: {output:?}");
}

#[test]
#[ignore = "requires Pandoc with Lua support and a PDF engine"]
fn markdown_cannot_embed_local_image_in_office_or_pdf() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = deep_folder(root);
    let input = dir.join("şehir ışıkları.md");
    let image = root.join("private.png");
    fs::copy("tests/fixtures/sample.png", &image).unwrap();
    let path = image
        .to_str()
        .unwrap()
        .replace('\\', "/")
        .replace(' ', "%20");
    let url = if cfg!(windows) {
        format!("file:///{path}")
    } else {
        format!("file://{path}")
    };
    let body = format!("# Document\n\n![description]({url})\n\n<script>alert(1)</script>\n");
    fs::write(&input, &body).unwrap();
    let mut permissions = fs::metadata(&input).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&input, permissions).unwrap();
    for ext in ["html", "docx", "pdf"] {
        convert(root, &input, ext);
    }
    let html = fs::read_to_string(input.with_extension("html")).unwrap();
    assert!(html.contains("description"));
    assert!(!html.contains("private.png") && !html.contains("<script>alert(1)"));
    let doc = zip::ZipArchive::new(fs::File::open(input.with_extension("docx")).unwrap()).unwrap();
    assert!(!doc
        .file_names()
        .any(|n| n.unwrap().starts_with("word/media/")));
    let pdf = fs::read(input.with_extension("pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    let compact: Vec<_> = pdf
        .into_iter()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    assert!(!compact
        .windows(b"/Subtype/Image".len())
        .any(|s| s == b"/Subtype/Image"));
    assert_eq!(fs::read_to_string(&input).unwrap(), body);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 4);
}

#[test]
#[ignore = "requires Pandoc on PATH for fixtures and LibreOffice for export"]
fn office_exports_four_formats_without_overwriting() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = deep_folder(root);
    fs::copy("tests/fixtures/notes.md", root.join("notes.md")).unwrap();
    fs::copy("tests/fixtures/table.csv", root.join("table.csv")).unwrap();
    convert(root, &root.join("table.csv"), "xlsx");
    for ext in ["docx", "odt", "pptx", "xlsx"] {
        let name = format!("table.{ext}");
        if ext != "xlsx" {
            let result = Command::new("pandoc")
                .current_dir(root)
                .args(["notes.md", "-o", &name])
                .output()
                .unwrap();
            assert!(result.status.success(), "{result:?}");
        }
        let input = dir.join(format!("Görsel {ext}.{ext}"));
        let original = fs::read(root.join(name)).unwrap();
        fs::write(&input, &original).unwrap();
        fs::write(input.with_extension("pdf"), b"keep").unwrap();
        convert(root, &input, "pdf");
        assert_eq!(fs::read(&input).unwrap(), original);
        assert_eq!(fs::read(input.with_extension("pdf")).unwrap(), b"keep");
        let output = fs::read(dir.join(format!("Görsel {ext} (1).pdf"))).unwrap();
        assert!(output.starts_with(b"%PDF") && output.trim_ascii_end().ends_with(b"%%EOF"));
    }
}
