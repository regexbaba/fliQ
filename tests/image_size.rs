use image::{GenericImageView, Rgba, RgbaImage};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .env("FLIQ_TEST_SESSION", "cli")
        .env("LOCALAPPDATA", dir)
        .args(args)
        .output()
        .unwrap()
}

fn noise() -> RgbaImage {
    let mut seed = 42_u32;
    RgbaImage::from_fn(640, 400, |x, _| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let [_, r, g, b] = seed.to_le_bytes();
        Rgba([r, g, b, if x < 80 { 0 } else { 255 }])
    })
}

#[test]
fn resize_preserves_original_aspect_alpha_and_existing_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let input = root.join("photo.png");
    noise().save(&input).unwrap();
    let original = fs::read(&input).unwrap();
    for (size, dims) in [("300x300", (300, 188)), ("50%", (320, 200))] {
        let result = run(root, &["resize", "--size", size, "photo.png"]);
        assert!(result.status.success(), "{result:?}");
        let output = fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p != &input && image::image_dimensions(p).ok() == Some(dims))
            .unwrap();
        let img = image::open(output).unwrap();
        assert_eq!(img.get_pixel(0, 0)[3], 0);
        assert_eq!(img.get_pixel(100, 100)[3], 255);
    }
    assert_eq!(
        image::image_dimensions(root.join("photo-resized.png")).unwrap(),
        (300, 188)
    );
    assert_eq!(fs::read(input).unwrap(), original);
    let skipped = run(root, &["resize", "--size", "3840x2160", "photo.png"]);
    assert!(
        skipped.status.success() && String::from_utf8_lossy(&skipped.stdout).contains("already")
    );
}

#[test]
fn file_caps_are_measured_for_each_format() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let pixels = noise();
    for (ext, kb) in [("jpg", 80), ("webp", 100), ("png", 300)] {
        let name = format!("test.{ext}");
        let input = root.join(&name);
        if ext == "jpg" {
            image::DynamicImage::ImageRgba8(pixels.clone())
                .into_rgb8()
                .save(&input)
                .unwrap()
        } else {
            pixels.save(&input).unwrap()
        }
        let original = fs::read(&input).unwrap();
        assert!(original.len() > kb * 1000);
        let result = run(root, &["fit-size", "--kb", &kb.to_string(), &name]);
        assert!(result.status.success(), "{result:?}");
        let output = root.join(format!("test-fitted.{ext}"));
        let bytes = fs::read(&output).unwrap();
        assert!(bytes.len() <= kb * 1000);
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::guess_format(&original).unwrap()
        );
        let img = image::open(output).unwrap();
        assert!((320..=640).contains(&img.width()));
        if ext != "jpg" {
            assert_eq!(img.get_pixel(0, 0)[3], 0);
        }
        assert_eq!(fs::read(input).unwrap(), original);
    }
}

#[test]
fn invalid_or_unreachable_requests_do_not_publish() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    noise().save(root.join("a.png")).unwrap();
    for size in ["0%", "101%", "0x10", "65536x1", "800", "50%x50%"] {
        assert!(!run(root, &["resize", "--size", size, "a.png"])
            .status
            .success());
    }
    for limit in ["0", "1", "1000001"] {
        assert!(!run(root, &["fit-size", "--kb", limit, "a.png"])
            .status
            .success());
    }
    assert!(run(root, &["fit-size", "--kb", "5000", "a.png"])
        .status
        .success());
    assert!(!fs::read_dir(root)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().contains("a-")));
}

#[test]
fn shell_style_calls_use_saved_limits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("fliQ")).unwrap();
    fs::write(
        root.join("fliQ/config.toml"),
        "resize='25%'\ntarget_kb=300\n",
    )
    .unwrap();
    noise().save(root.join("a.png")).unwrap();
    for op in ["resize", "fit-size"] {
        let result = run(root, &[op, "a.png"]);
        assert!(result.status.success(), "{result:?}");
    }
    assert_eq!(
        image::image_dimensions(root.join("a-resized.png")).unwrap(),
        (160, 100)
    );
    assert!(fs::metadata(root.join("a-fitted.png")).unwrap().len() <= 300000);
}

#[test]
fn profiles_preserve_aspect_ratio_and_never_replace_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    RgbaImage::new(2400, 120).save(root.join("a.png")).unwrap();
    RgbaImage::new(4, 8).save(root.join("b.png")).unwrap();
    fs::write(root.join("a-web.webp"), b"existing").unwrap();
    for (id, name, width) in [
        ("web", "a-web (1).webp", 1920),
        ("email", "a-email.jpg", 1280),
        ("social", "a-social.jpg", 1080),
    ] {
        let result = run(root, &["profile", "--id", id, "a.png", "b.png"]);
        assert!(result.status.success(), "{result:?}");
        assert_eq!(
            image::image_dimensions(root.join(name)).unwrap(),
            (width, width / 20)
        );
    }
    assert_eq!(
        image::image_dimensions(root.join("b-web.webp")).unwrap(),
        (4, 8)
    );
    assert_eq!(fs::read(root.join("a-web.webp")).unwrap(), b"existing");
    assert_eq!(
        image::open(root.join("b-email.jpg"))
            .unwrap()
            .to_rgb8()
            .get_pixel(0, 0)
            .0,
        [255; 3]
    );
}

#[test]
fn saved_profile_accepts_only_safe_ids_and_valid_settings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("fliQ")).unwrap();
    noise().save(root.join("photo.png")).unwrap();
    let config = r#"[[profiles]]
id="custom-abc"
name="Özel & küçük"
format="png"
width=160
height=160
quality=100
"#;
    for (old, new, id) in [
        ("width=160", "width=0", "custom-abc"),
        ("custom-abc", "custom-../abc", "custom-../abc"),
        ("png", "pdf", "custom-abc"),
        ("100", "101", "custom-abc"),
        ("custom-abc", "custom-abc", "missing"),
    ] {
        fs::write(root.join("fliQ/config.toml"), config.replace(old, new)).unwrap();
        assert!(!run(root, &["profile", "--id", id, "photo.png"])
            .status
            .success());
    }
    // The result carries the name of the profile, or its ID if nothing is left.
    for (name, suffix) in [
        ("Özel & küçük", "Özel-küçük"),
        (r"..\\Blog: 1.5x?.", "Blog-1.5x"),
        ("%*?", "custom-abc"),
    ] {
        fs::write(
            root.join("fliQ/config.toml"),
            config.replace("Özel & küçük", name),
        )
        .unwrap();
        let result = run(root, &["profile", "--id", "custom-abc", "photo.png"]);
        assert!(result.status.success(), "{result:?}");
        assert_eq!(
            image::image_dimensions(root.join(format!("photo-{suffix}.png"))).unwrap(),
            (160, 100)
        );
    }
}

#[test]
fn heic_fit_skips_within_limit_and_rejects_compress_and_strip() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut heic = vec![0, 0, 0, 0x18];
    heic.extend_from_slice(b"ftypheic");
    heic.extend_from_slice(&[0; 12]);
    let mut heif = vec![0, 0, 0, 0x18];
    heif.extend_from_slice(b"ftypmif1");
    heif.extend_from_slice(&[0; 12]);
    fs::write(root.join("photo.heic"), &heic).unwrap();
    fs::write(root.join("photo.heif"), &heif).unwrap();

    for name in ["photo.heic", "photo.heif"] {
        let skipped = run(root, &["fit-size", "--kb", "1", name]);
        assert!(skipped.status.success(), "{skipped:?}");
        assert!(
            String::from_utf8_lossy(&skipped.stdout).contains("already"),
            "{skipped:?}"
        );
    }
    assert!(!root.join("photo-fitted.jpg").exists());

    for action in ["compress", "strip"] {
        let failed = run(root, &[action, "photo.heic"]);
        assert!(!failed.status.success(), "{action}: {failed:?}");
        let stderr = String::from_utf8_lossy(&failed.stderr);
        assert!(stderr.contains("(FQ-202)"), "{action}: {stderr}");
    }

    // Resize and profile accept HEIC and fail only at WIC decode on this stub.
    for args in [
        &["resize", "--size", "50%", "photo.heic"][..],
        &["profile", "--id", "web", "photo.heic"],
    ] {
        let result = run(root, args);
        assert!(!result.status.success(), "{args:?}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            !stderr.contains("(FQ-201)") && !stderr.contains("(FQ-202)"),
            "{args:?}: {stderr}"
        );
    }
}
