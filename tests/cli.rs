use std::process::Command;

#[cfg(windows)]
#[test]
fn long_unicode_path_with_read_only_input() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let deep = dir.path().join("a".repeat(120)).join("b".repeat(120));
    fs::create_dir_all(&deep).unwrap();
    let input = deep.join("İğdır Çeşme şü ö.webp");
    let original = include_bytes!("fixtures/sample.webp");
    fs::write(&input, original).unwrap();
    let permissions = fs::metadata(&input).unwrap().permissions();
    let mut read_only = permissions.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&input, read_only).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .env("APPDATA", dir.path())
        .env("FLIQ_TEST_SESSION", "cli")
        .arg("convert")
        .arg(&input)
        .args(["--to", "png"])
        .output()
        .unwrap();
    fs::set_permissions(&input, permissions).unwrap();
    assert!(result.status.success(), "{result:?}");
    assert_eq!(fs::read(input.clone()).unwrap(), original);
    image::open(input.with_extension("png")).unwrap();
}

#[test]
fn help_and_version_succeed() {
    let help = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    for option in ["convert", "register", "unregister", "--version"] {
        assert!(text.contains(option));
    }
    let version = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        concat!("fliq ", env!("CARGO_PKG_VERSION"))
    );
}

/// WinGet starts every installed program without arguments and takes any other
/// exit code for a broken installation.
#[test]
fn a_bare_start_shows_the_help_and_succeeds() {
    for exe in [env!("CARGO_BIN_EXE_fliq"), env!("CARGO_BIN_EXE_fliqw")] {
        let bare = Command::new(exe).output().unwrap();
        assert!(bare.status.success(), "{exe}: {bare:?}");
    }
    let bare = Command::new(env!("CARGO_BIN_EXE_fliq")).output().unwrap();
    assert!(String::from_utf8(bare.stdout).unwrap().contains("convert"));
    // A wrong command still fails.
    let wrong = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .arg("no-such-command")
        .output()
        .unwrap();
    assert_eq!(wrong.status.code(), Some(2));
}

#[test]
fn combined_pictures_follow_their_names_or_the_given_order() {
    let dir = tempfile::tempdir().unwrap();
    // The width tells the pages apart.
    let files = [("page 10.png", 30), ("page 2.png", 20), ("page 1.png", 10)].map(|(name, w)| {
        let path = dir.path().join(name);
        image::RgbImage::new(w, 8).save(&path).unwrap();
        path
    });
    for (flags, output, expected) in [
        (&[][..], "page 1-combined.pdf", [10, 20, 30]),
        (&["--keep-order"], "page 10-combined.pdf", [30, 20, 10]),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
            .env("APPDATA", dir.path())
            .env("FLIQ_TEST_SESSION", "cli-combine")
            .arg("combine-pdf")
            .args(flags)
            .args(&files)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        let pdf = lopdf::Document::load(dir.path().join(output)).unwrap();
        let widths: Vec<_> = pdf
            .get_pages()
            .values()
            .map(|page| pdf.get_page_images(*page).unwrap()[0].width)
            .collect();
        assert_eq!(widths, expected);
    }
}

#[test]
fn both_front_ends_skip_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    for exe in [env!("CARGO_BIN_EXE_fliq"), env!("CARGO_BIN_EXE_fliqw")] {
        let result = Command::new(exe)
            .env("APPDATA", dir.path())
            .env("LOCALAPPDATA", dir.path())
            .env("FLIQ_TEST_SESSION", format!("skip-{}", std::process::id()))
            .args(["convert", "tests/fixtures/sample.png", "--to", "png"])
            .output()
            .unwrap();
        assert!(result.status.success());
        let line = String::from_utf8(result.stdout).unwrap().replace('\\', "/");
        assert!(
            line.starts_with("✓ ")
                && line
                    .trim()
                    .ends_with("tests/fixtures/sample.png: already PNG")
        );
    }
}

#[test]
fn mixed_batch_continues_in_order() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy("tests/fixtures/sample.gif", dir.path().join("iki kare.gif")).unwrap();
    std::fs::write(dir.path().join("bad.txt"), b"not an image").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir.path())
        .env("APPDATA", dir.path())
        .env("FLIQ_TEST_SESSION", "cli")
        .args([
            "convert",
            "bad.txt",
            "iki kare.gif",
            "iki kare.gif",
            "--to",
            "png",
        ])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    let errors = String::from_utf8(result.stderr).unwrap();
    assert!(errors.contains("✗ bad.txt: unsupported format"));
    // The animation is kept, so there is nothing to warn about.
    assert!(!errors.contains("warning"), "{errors}");
    assert_eq!(
        String::from_utf8(result.stdout)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        [
            "✓ iki kare.gif → iki kare.png",
            "✓ iki kare.gif → iki kare (1).png"
        ]
    );
    let first = image::open(dir.path().join("iki kare.png"))
        .unwrap()
        .into_rgba8();
    assert_eq!(first.get_pixel(24, 8).0, [225, 30, 0, 255]);
}

#[test]
fn windowed_errors_go_to_local_app_data() {
    let dir = tempfile::tempdir().unwrap();
    for (args, code) in [
        (vec!["convert", "missing.png", "--to", "jpg"], 1),
        (vec!["convert", "missing.png"], 2),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_fliqw"))
            .env("FLIQ_TEST_SESSION", format!("error-{}", std::process::id()))
            .env("APPDATA", dir.path())
            .env("LOCALAPPDATA", dir.path())
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(code));
        // Only Windows routes conversions through the Explorer worker.
        if cfg!(windows) || code == 2 {
            assert!(result.stderr.is_empty());
        } else {
            assert!(String::from_utf8(result.stderr)
                .unwrap()
                .contains("missing.png"));
        }
    }
    let text = std::fs::read_to_string(dir.path().join("fliQ/logs/fliq.log")).unwrap();
    if cfg!(windows) {
        assert!(text.contains("missing.png"));
    }
    assert!(text.contains("--to"));
}

#[test]
fn mixed_raster_batch_keeps_good_outputs_after_a_decode_failure() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let small = include_bytes!("fixtures/sample.png");
    std::fs::write(root.join("small.png"), small).unwrap();
    // A readable header followed by truncated data exercises the shared-slot error path.
    std::fs::write(root.join("broken.png"), &small[..41]).unwrap();
    let large = image::RgbImage::from_pixel(2101, 1000, image::Rgb([7, 14, 21]));
    large.save(root.join("large.png")).unwrap();
    for target in ["bmp", "tiff"] {
        let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
            .current_dir(root)
            .env("APPDATA", root)
            .env("FLIQ_TEST_SESSION", "cli")
            .env("XDG_CONFIG_HOME", root)
            .args([
                "convert",
                "small.png",
                "broken.png",
                "large.png",
                "small.png",
                "--to",
                target,
            ])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&result.stderr).contains("broken.png"));
        assert!(!root.join(format!("broken.{target}")).exists());
        for name in ["small", "small (1)"] {
            let decoded = image::open(root.join(format!("{name}.{target}"))).unwrap();
            assert_eq!(
                decoded.to_rgba8(),
                image::load_from_memory(small).unwrap().to_rgba8()
            );
        }
        let decoded = image::open(root.join(format!("large.{target}"))).unwrap();
        assert_eq!(decoded.as_rgb8().unwrap(), &large);
    }
    assert_eq!(std::fs::read(root.join("small.png")).unwrap(), small);
}

#[test]
fn every_failure_carries_the_code_of_its_cause() {
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let picture = fs::read("tests/fixtures/sample.png").unwrap();
    fs::write(dir.join("good.png"), &picture).unwrap();
    fs::write(dir.join("cut.png"), &picture[..picture.len() / 2]).unwrap();
    fs::write(dir.join("empty.png"), b"").unwrap();
    fs::write(dir.join("note.txt"), b"plain text").unwrap();
    fs::write(
        dir.join("locked.docx"),
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1 encrypted",
    )
    .unwrap();
    // Windows-1254 text is read, but no text holds a zero byte.
    let csv = [&b"ad,\xfe\xfdehir\n"[..], &[b'1'; 80], b"\0\n"].concat();
    fs::write(dir.join("bad.csv"), csv).unwrap();
    let run = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
            .current_dir(dir)
            .env("APPDATA", dir)
            .env("FLIQ_TEST_SESSION", "cli")
            .env("LOCALAPPDATA", dir)
            .args(args)
            .output()
            .unwrap();
        assert!(!result.status.success(), "{result:?}");
        String::from_utf8(result.stderr).unwrap()
    };
    for (file, to, code) in [
        ("gone.png", "webp", 101),
        ("note.txt", "png", 201),
        ("good.png", "mp4", 202),
        ("good.png", "nonsense", 202),
        ("empty.png", "webp", 203),
        ("cut.png", "webp", 301),
        ("locked.docx", "pdf", 412),
        ("bad.csv", "xlsx", 408),
    ] {
        let errors = run(&["convert", "--to", to, file]);
        let mut lines = errors.lines();
        let line = lines.next().unwrap();
        assert!(line.starts_with(&format!("✗ {file}: ")), "{errors}");
        assert!(line.ends_with(&format!(" (FQ-{code})")), "{errors}");
        assert_eq!(
            lines.collect::<Vec<_>>(),
            ["Error codes explained: https://fliqconvert.vercel.app/en/errors"]
        );
    }
    // A group names the file that stopped it.
    let errors = run(&["combine-pdf", "good.png", "empty.png"]);
    assert!(
        errors.starts_with("✗ empty.png: the file is empty (FQ-203)"),
        "{errors}"
    );
    fs::create_dir_all(dir.join("fliQ")).unwrap();
    fs::write(dir.join("fliQ/config.toml"), "language = \"tr\"\n").unwrap();
    let help = "Hata kodlarının açıklamaları: https://fliqconvert.vercel.app/tr/errors";
    for (args, line) in [
        (
            &["convert", "--to", "webp", "empty.png"][..],
            "✗ empty.png: Dosya boş (FQ-203)",
        ),
        (
            &["convert", "--to", "webp", "gone.png"],
            "✗ gone.png: Dosya bulunamadı (FQ-101)",
        ),
        (
            &["combine-pdf", "good.png", "empty.png"],
            "✗ empty.png: Dosya boş (FQ-203)",
        ),
        // The whole command stops before any file is read.
        (
            &["profile", "--id", "nonsense", "good.png"],
            "✗ Görsel profili yok veya geçersiz (FQ-305)",
        ),
    ] {
        assert_eq!(run(args).lines().collect::<Vec<_>>(), [line, help]);
    }
}

#[test]
fn results_and_warnings_follow_the_language() {
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::copy("tests/fixtures/sample.gif", dir.join("a.gif")).unwrap();
    fs::copy("tests/fixtures/sample.gif", dir.join("b.gif")).unwrap();
    fs::copy("tests/fixtures/sample.png", dir.join("c.png")).unwrap();
    fs::create_dir_all(dir.join("fliQ")).unwrap();
    fs::write(dir.join("fliQ/config.toml"), "language = \"tr\"\n").unwrap();
    for (args, stdout, stderr) in [
        (
            &["convert", "--to", "jpg", "a.gif"][..],
            "✓ a.gif → a.jpg",
            "uyarı: a.gif: hareketli görsel, yalnızca ilk karesi dönüştürüldü",
        ),
        (
            &["combine-pdf", "a.gif", "b.gif"],
            "✓ Birleştirildi: a-combined.pdf",
            "uyarı: 2 hareketli dosyanın yalnızca ilk karesi alındı",
        ),
        (
            &["convert", "--to", "png", "c.png"],
            "✓ c.png: zaten PNG",
            "",
        ),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
            .current_dir(dir)
            .env("APPDATA", dir)
            .env("FLIQ_TEST_SESSION", "cli")
            .env("LOCALAPPDATA", dir)
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert_eq!(String::from_utf8_lossy(&result.stdout).trim_end(), stdout);
        assert_eq!(String::from_utf8_lossy(&result.stderr).trim_end(), stderr);
    }
}

#[test]
#[cfg(windows)]
fn a_file_open_elsewhere_is_reported_as_in_use() {
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("open.png");
    fs::copy("tests/fixtures/sample.png", &path).unwrap();
    let _lock = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .env("APPDATA", tmp.path())
        .env("FLIQ_TEST_SESSION", "cli")
        .env("LOCALAPPDATA", tmp.path())
        .args(["convert", "--to", "webp"])
        .arg(&path)
        .output()
        .unwrap();
    let errors = String::from_utf8(result.stderr).unwrap();
    assert!(errors.contains("(FQ-103)"), "{errors}");
}
