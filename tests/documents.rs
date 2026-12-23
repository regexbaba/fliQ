use std::{fs, path::Path, process::Command};

fn fixture(dir: &Path, source: &str, name: &str) {
    fs::copy(Path::new("tests/fixtures").join(source), dir.join(name)).unwrap();
}

fn run(dir: &Path, args: &[&str]) {
    let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .args(args)
        .output()
        .unwrap();
    assert!(result.status.success(), "{args:?} {result:?}");
}

#[test]
fn svg_scales_preserves_alpha_and_exports() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fixture(dir, "drawing.svg", "çizim 1.svg");
    for format in ["png", "jpg", "ico", "pdf"] {
        run(dir, &["convert", "çizim 1.svg", "--to", format]);
    }
    let pixels = image::open(dir.join("çizim 1.png")).unwrap().into_rgba8();
    assert_eq!(pixels.dimensions(), (60, 40));
    assert!(pixels.get_pixel(1, 1)[3].abs_diff(128) <= 1);
    assert_eq!(
        image::image_dimensions(dir.join("çizim 1.jpg")).unwrap(),
        (60, 40)
    );
    assert!(image::open(dir.join("çizim 1.ico")).is_ok());
    assert!(fs::read(dir.join("çizim 1.pdf"))
        .unwrap()
        .starts_with(b"%PDF"));
}

#[test]
fn table_round_trip_and_json_preserve_identifiers() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fixture(dir, "table.csv", "data.csv");
    run(dir, &["convert", "data.csv", "--to", "xlsx"]);
    for format in ["csv", "json"] {
        run(dir, &["convert", "data.xlsx", "--to", format]);
    }
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("data.json")).unwrap()).unwrap();
    assert_eq!(json[0]["id"], "00123");
    assert_eq!(json[0]["name"], "İzmir, Türkiye");
    assert!(fs::read_to_string(dir.join("data (1).csv"))
        .unwrap()
        .contains("00045"));
    assert_eq!(
        fs::read(dir.join("data.csv")).unwrap(),
        include_bytes!("fixtures/table.csv")
    );
}

fn combine(dir: &Path) {
    fixture(dir, "drawing.svg", "a.svg");
    fixture(dir, "sample.png", "z.png");
    run(dir, &["combine-pdf", "z.png", "a.svg"]);
    let data = fs::read(dir.join("a-combined.pdf")).unwrap();
    assert!(String::from_utf8_lossy(&data).contains("/Count 2"));
}

#[test]
fn combined_pdf_never_overwrites() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    combine(dir);
    run(dir, &["combine-pdf", "z.png", "a.svg"]);
    assert!(dir.join("a-combined (1).pdf").exists());
}

#[cfg(windows)]
#[test]
fn pdfium_tampered_cache_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let work = tmp.path().join("work");
    fs::create_dir(&work).unwrap();
    fs::write(work.join("doc.pdf"), b"%PDF-1.4\n%%EOF\n").unwrap();
    let map: serde_json::Value =
        serde_json::from_str(include_str!("../assets/formats.json")).unwrap();
    let bin = tmp
        .path()
        .join("fliQ/pdfium")
        .join(map["pdfium"]["sha256"].as_str().unwrap());
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("pdfium.dll"), b"not the pinned library").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(&work)
        .env("LOCALAPPDATA", tmp.path())
        .env("APPDATA", tmp.path())
        .args(["convert", "doc.pdf", "--to", "png"])
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("SHA-256 mismatch"),
        "{output:?}"
    );
    // Neither a page folder nor a staging directory is left behind.
    let names: Vec<_> = fs::read_dir(&work)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["doc.pdf"]);
}

#[cfg(windows)]
fn registered(exe: &str) -> bool {
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        RegKey,
    };
    let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .any(|hive| RegKey::predef(hive).open_subkey(&key).is_ok())
}

/// Run with no tool on PATH or in the default install folders. Tools that
/// are registered under App Paths may still be found, so callers accept
/// either a clean conversion or a download hint.
#[cfg(windows)]
fn isolated(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .env("LOCALAPPDATA", dir)
        .env("ProgramFiles", dir)
        .env("ProgramFiles(x86)", dir)
        .env("PATH", "")
        .args(args)
        .output()
        .unwrap()
}

#[test]
#[cfg(windows)]
fn markdown_starting_with_html_and_missing_external_tools() {
    use fliq::formats::{detect, Format};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let readme = dir.join("README.md");
    fs::write(&readme, "<p align=center>hi</p>\n\n# fliQ\n").unwrap();
    assert_eq!(detect(&readme).unwrap(), Format::Md);

    let output = isolated(dir, &["convert", "README.md", "--to", "html"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("unsupported format"), "{stderr}");
    if output.status.success() {
        assert!(dir.join("README.html").is_file());
    } else {
        assert!(
            stderr.contains("Install Pandoc from https://pandoc.org/installing.html"),
            "{stderr}"
        );
    }

    // A real LibreOffice would spend its timeout on this stub document.
    if registered("soffice.exe") {
        return;
    }
    let docx = dir.join("letter.docx");
    let mut zip = zip::ZipWriter::new(fs::File::create(&docx).unwrap());
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("word/document.xml", options).unwrap();
    std::io::Write::write_all(&mut zip, b"<w:document/>").unwrap();
    zip.finish().unwrap();
    assert_eq!(detect(&docx).unwrap(), Format::Docx);
    let output = isolated(dir, &["convert", "letter.docx", "--to", "pdf"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{output:?}");
    assert!(
        stderr.contains("https://www.libreoffice.org/download/download-libreoffice/"),
        "{stderr}"
    );
    assert!(!dir.join("letter.pdf").exists());
}

#[test]
#[cfg(windows)]
fn combine_pdf_sorts_by_name_and_supports_windowed_merge() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fixture(dir, "sample.png", "z.png");
    fixture(dir, "drawing.svg", "a.svg");
    let session = format!("combine-{}", std::process::id());
    // Classic Explorer starts one process per selected file. The queue joins
    // invocations for the same folder that arrive within its debounce window.
    let barrier = std::sync::Barrier::new(2);
    let outputs: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = ["z.png", "a.svg"]
            .map(|file| {
                let (barrier, session) = (&barrier, &session);
                scope.spawn(move || {
                    let mut command = Command::new(env!("CARGO_BIN_EXE_fliqw"));
                    command
                        .current_dir(dir)
                        .env("APPDATA", dir)
                        .env("LOCALAPPDATA", dir)
                        .env("FLIQ_TEST_SESSION", session)
                        .args(["combine-pdf", file]);
                    barrier.wait();
                    command.output().unwrap()
                })
            })
            .into_iter()
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let log = fs::read_to_string(dir.join("fliQ/logs/fliq.log")).unwrap_or_default();
    for output in &outputs {
        assert!(output.status.success(), "{output:?} {log}");
    }
    let data = fs::read(dir.join("a-combined.pdf")).unwrap();
    assert!(String::from_utf8_lossy(&data).contains("/Count 2"), "{log}");
    for name in ["z.pdf", "a-combined (1).pdf"] {
        assert!(!dir.join(name).exists(), "{name} {log}");
    }
    assert_eq!(
        fs::read(dir.join("z.png")).unwrap(),
        fs::read("tests/fixtures/sample.png").unwrap()
    );
    assert_eq!(
        fs::read(dir.join("a.svg")).unwrap(),
        include_bytes!("fixtures/drawing.svg")
    );
}

#[test]
#[ignore = "requires the pinned PDFium pack"]
fn jpeg_orientations_render_like_the_image_decoder() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let pixels = image::RgbImage::from_fn(96, 64, |x, y| {
        image::Rgb([
            if x < 48 { 220 } else { 20 },
            if y < 32 { 220 } else { 20 },
            80,
        ])
    });
    let mut args = vec!["combine-pdf".to_owned()];
    for turn in 1..=8 {
        let name = format!("{turn}.jpg");
        fs::write(dir.join(&name), tagged_jpeg(&pixels, turn)).unwrap();
        args.push(name);
    }
    run(dir, &args.iter().map(String::as_str).collect::<Vec<_>>());
    run(dir, &["convert", "1-combined.pdf", "--to", "png"]);
    for turn in 1..=8 {
        let mut expected = image::DynamicImage::ImageRgb8(pixels.clone());
        expected.apply_orientation(image::metadata::Orientation::from_exif(turn).unwrap());
        let expected = expected.into_rgb8();
        let page = image::open(dir.join(format!("1-combined-pages/page-{turn:03}.png")))
            .unwrap()
            .into_rgb8();
        assert_eq!(
            page.dimensions(),
            (2 * expected.width(), 2 * expected.height())
        );
        for x in [12, expected.width() - 12] {
            for y in [12, expected.height() - 12] {
                let actual = page.get_pixel(2 * x, 2 * y);
                let wanted = expected.get_pixel(x, y);
                assert!(
                    actual
                        .0
                        .iter()
                        .zip(wanted.0)
                        .all(|(a, b)| a.abs_diff(b) < 12),
                    "orientation {turn}: {actual:?} vs {wanted:?}"
                );
            }
        }
    }
}

fn tagged_jpeg(pixels: &image::RgbImage, turn: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
        .encode_image(pixels)
        .unwrap();
    let mut tags = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    tags.extend_from_slice(&[turn, 0, 0, 0, 0, 0, 0, 0]);
    tags.extend_from_slice(b"GPS-secret");
    let mut header = vec![0xff, 0xe1];
    header.extend_from_slice(&((tags.len() + 2) as u16).to_be_bytes());
    header.extend(tags);
    header.extend_from_slice(b"\xff\xfe\0\x09private");
    bytes.splice(2..2, header);
    bytes
}

#[test]
fn combined_jpegs_keep_scans_without_metadata() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut total = 0;
    let mut scans = Vec::new();
    for i in 1..=3 {
        let pixels = image::RgbImage::from_fn(640, 480, |x, y| {
            image::Rgb([(x * y) as u8, (x + i * y) as u8, (x ^ y) as u8])
        });
        let bytes = tagged_jpeg(&pixels, i as u8);
        total += bytes.len();
        let start = bytes.windows(2).position(|p| p == b"\xff\xda").unwrap();
        scans.push(bytes[start..].to_vec());
        fs::write(dir.join(format!("{i}.jpg")), bytes).unwrap();
    }
    run(dir, &["combine-pdf", "3.jpg", "1.jpg", "2.jpg"]);
    let pdf = fs::read(dir.join("1-combined.pdf")).unwrap();
    assert!(pdf.len().abs_diff(total) < 4096);
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("-640 0 0 480 640 0 cm"));
    assert!(text.contains("-640 0 0 -480 640 480 cm"));
    for scan in scans {
        assert!(pdf.windows(scan.len()).any(|p| p == scan));
    }
    for tag in ["Exif", "GPS-secret", "private", "JFIF"] {
        assert!(!pdf.windows(tag.len()).any(|p| p == tag.as_bytes()));
    }
    assert_eq!(pdf.windows(10).filter(|p| *p == b"/DCTDecode").count(), 3);
    run(dir, &["convert", "1.jpg", "--to", "pdf"]);
    assert!(dir.join("1.pdf").is_file());
}

#[test]
#[ignore = "requires the pinned PDFium pack"]
fn concurrent_pdf_pages_are_thread_safe() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    combine(dir);
    run(dir, &["convert", "z.png", "--to", "pdf"]);
    // One command converts both files in parallel on the Rayon pool.
    run(dir, &["convert", "a-combined.pdf", "z.pdf", "--to", "png"]);
    let (w, h) = image::image_dimensions(dir.join("z.png")).unwrap();
    for (page, dimensions) in [
        ("a-combined-pages/page-001.png", (120, 80)),
        ("a-combined-pages/page-002.png", (2 * w, 2 * h)),
        ("z-pages/page-001.png", (2 * w, 2 * h)),
    ] {
        assert_eq!(image::image_dimensions(dir.join(page)).unwrap(), dimensions);
    }
    assert!(!dir.join("z-pages/page-002.png").exists());
}

#[test]
#[ignore = "requires the pinned PDFium pack"]
fn pages_follow_filename_order_and_keep_previous_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    combine(dir);
    for format in ["png", "jpg"] {
        run(dir, &["convert", "a-combined.pdf", "--to", format]);
    }
    let (w, h) = image::image_dimensions(dir.join("z.png")).unwrap();
    for (folder, extension) in [("a-combined-pages", "png"), ("a-combined-pages (1)", "jpg")] {
        for (page, dimensions) in [(1, (120, 80)), (2, (2 * w, 2 * h))] {
            assert_eq!(
                image::image_dimensions(dir.join(format!("{folder}/page-{page:03}.{extension}")))
                    .unwrap(),
                dimensions
            );
        }
    }
}

#[test]
fn failed_later_page_does_not_publish_partial_pdf() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fixture(dir, "sample.png", "a.png");
    fs::write(dir.join("z.svg"), b"<svg>broken").unwrap();
    fs::write(dir.join("a-combined.pdf"), b"original").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .args(["combine-pdf", "a.png", "z.svg"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert_eq!(fs::read(dir.join("a-combined.pdf")).unwrap(), b"original");
    assert_eq!(
        fs::read(dir.join("a.png")).unwrap(),
        include_bytes!("fixtures/sample.png")
    );
    assert_eq!(fs::read_dir(dir).unwrap().count(), 4); // The three files and config directory.
}

#[test]
#[ignore = "requires the pinned PDFium pack"]
fn combined_pdf_has_valid_offsets_across_many_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let names: Vec<_> = (1..=40)
        .rev()
        .map(|i| format!("photo-{i:02}.png"))
        .collect();
    for name in &names {
        fixture(dir, "sample.png", name);
    }
    let mut args = vec!["combine-pdf"];
    args.extend(names.iter().map(String::as_str));
    run(dir, &args);
    run(dir, &["convert", "photo-01-combined.pdf", "--to", "png"]);
    let pages = dir.join("photo-01-combined-pages");
    assert_eq!(fs::read_dir(&pages).unwrap().count(), 40);
    let first = fs::read(pages.join("page-001.png")).unwrap();
    for i in 2..=40 {
        assert_eq!(
            fs::read(pages.join(format!("page-{i:03}.png"))).unwrap(),
            first
        );
    }
}
