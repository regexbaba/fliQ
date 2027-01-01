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
#[ignore = "requires Pandoc with Lua support on PATH"]
fn word_to_markdown_keeps_text_and_pictures() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = deep_folder(root);
    fs::copy("tests/fixtures/sample.png", root.join("sample.png")).unwrap();
    let text = "---\ntitle: Gezi *notları*\nsubtitle: Alt başlık\nauthor: [Ada, Can]\ndate: 1 Ocak\n---\n\n\
        # Şehir\n\n**bold** [web](https://example.com/) [file](file:///C:/private.txt) note[^1]\n\n\
        ![Cover](sample.png){width=3cm}\n\nInline ![](sample.png) picture\n\n\
        | Ad | Sayı |\n|----|-----:|\n| İzmir | 12,5 |\n\n[^1]: Footnote.\n";
    fs::write(root.join("source.md"), text).unwrap();
    let input = dir.join("Gezi notları (son).docx");
    let made = Command::new("pandoc")
        .current_dir(root)
        .args(["source.md", "-o", "source.docx"])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    fs::copy(root.join("source.docx"), &input).unwrap();
    let original = fs::read(&input).unwrap();

    convert(root, &input, "md");
    convert(root, &input, "md");
    for copy in ["", " (1)"] {
        let output = dir.join(format!("Gezi notları (son){copy}.md"));
        let markdown = fs::read_to_string(output).unwrap();
        let link = copy
            .replace(' ', "%20")
            .replace('(', "%28")
            .replace(')', "%29");
        let picture = format!("(Gezi%20notları%20%28son%29-media{link}/image1.png)");
        assert!(
            markdown.contains(&format!("![Cover]{picture}")),
            "{markdown}"
        );
        assert!(
            markdown.contains(&format!("Inline ![]{picture}")),
            "{markdown}"
        );
        let top = "# Gezi *notları*\n\nAlt başlık\n\nAda\n\nCan\n\n1 Ocak\n\n# Şehir\n";
        assert!(
            markdown.replace("\r\n", "\n").starts_with(top),
            "{markdown}"
        );
        for kept in [
            "# Şehir",
            "**bold** [web](https://example.com/) file note[^1]",
            "| İzmir |",
            "[^1]: Footnote.",
        ] {
            assert!(markdown.contains(kept), "{kept}: {markdown}");
        }
        assert!(!markdown.contains("private") && !markdown.contains("fliq-"));
        let folder = dir.join(format!("Gezi notları (son)-media{copy}"));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        assert_eq!(
            fs::read(folder.join("image1.png")).unwrap(),
            fs::read("tests/fixtures/sample.png").unwrap()
        );
    }
    assert_eq!(fs::read(&input).unwrap(), original);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 5);
}

#[test]
#[ignore = "requires Pandoc with Lua support on PATH"]
fn word_to_markdown_never_loads_linked_pictures() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let private = root.join("private.png");
    fs::copy("tests/fixtures/sample.png", &private).unwrap();
    let local = format!("file:///{}", private.to_str().unwrap().replace('\\', "/"));
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let web = format!("http://{}/remote.png", server.local_addr().unwrap());

    let drawing = |id: &str| {
        format!(
            r#"<w:p><w:r><w:t>Before </w:t></w:r><w:r><w:drawing><wp:inline><wp:extent cx="9525" cy="9525"/><wp:docPr id="1" name="p" descr="picture {id}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:blipFill><a:blip r:link="{id}"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
        )
    };
    let relation = |id: &str, target: &str| {
        format!(
            r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="{target}" TargetMode="External"/>"#
        )
    };
    let parts = [
        ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_owned()),
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_owned()),
        ("word/_rels/document.xml.rels", format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}{}</Relationships>"#, relation("rId1", &web), relation("rId2", &local))),
        ("word/document.xml", format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>{}{}</w:body></w:document>"#, drawing("rId1"), drawing("rId2"))),
    ];
    let input = root.join("linked.docx");
    let mut zip = zip::ZipWriter::new(fs::File::create(&input).unwrap());
    for (name, body) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();

    convert(root, &input, "md");
    let markdown = fs::read_to_string(input.with_extension("md")).unwrap();
    assert_eq!(markdown.matches("Before").count(), 2, "{markdown}");
    assert!(
        !markdown.contains("![") && !markdown.contains("<img"),
        "{markdown}"
    );
    assert!(!markdown.contains("private.png"), "{markdown}");
    assert!(!root.join("linked-media").exists());
    assert!(server.accept().is_err(), "the linked picture was requested");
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
