use fliq::{
    config::Config,
    formats::Format,
    i18n::Translator,
    shell::{effective_menu, linux, macos},
    usage::Usage,
};
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn run_fliq(dir: &Path, args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .env("FLIQ_TEST_SESSION", "cli")
        .env("LOCALAPPDATA", dir)
        .env("HOME", dir)
        .env("XDG_DATA_HOME", dir)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

#[test]
fn menu_option_terminator_protects_leading_dash() {
    let tmp = tempfile::tempdir().unwrap();
    fs::copy("tests/fixtures/sample.webp", tmp.path().join("-odd.webp")).unwrap();
    run_fliq(tmp.path(), &["convert", "--to", "png", "--", "-odd.webp"]);
    assert!(tmp.path().join("-odd.png").is_file());
}

#[test]
fn concurrent_processes_keep_every_successful_conversion() {
    use std::{sync::Barrier, thread};
    const COUNT: usize = 30;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    Config {
        max_threads: 1,
        ..Config::default()
    }
    .save_to(&dir.join("fliQ/config.toml"))
    .unwrap();
    for i in 0..COUNT {
        fs::copy(
            "tests/fixtures/sample.webp",
            dir.join(format!("image {i}.webp")),
        )
        .unwrap();
    }
    let barrier = Barrier::new(COUNT);
    thread::scope(|scope| {
        for i in 0..COUNT {
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                run_fliq(dir, &["convert", &format!("image {i}.webp"), "--to", "jpg"]);
            });
        }
    });
    for i in 0..COUNT {
        assert!(dir.join(format!("image {i}.jpg")).is_file());
    }
    let history = Usage::load_from(&dir.join("fliQ/usage.json"));
    assert_eq!(history.counts["webp"]["jpg"], COUNT as u64);
    assert!(!dir.join("nautilus").exists());
    assert!(!dir.join("Library/Services").exists());
}

#[test]
fn usage_tracks_content_and_excludes_skips_failures_actions_and_opt_out() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for name in ["şehir ışıkları.png", "no-extension", "wrong.jpg"] {
        fs::copy("tests/fixtures/sample.webp", dir.join(name)).unwrap();
        run_fliq(dir, &["convert", name, "--to", "png"]);
    }
    run_fliq(dir, &["convert", "wrong.jpg", "--to", "webp"]);
    run_fliq(dir, &["strip", "wrong.jpg"]);
    let failure = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .env("FLIQ_TEST_SESSION", "cli")
        .args(["convert", "absent.webp", "--to", "png"])
        .output()
        .unwrap();
    assert!(!failure.status.success());
    Config {
        adaptive_ordering: false,
        ..Config::default()
    }
    .save_to(&dir.join("fliQ/config.toml"))
    .unwrap();
    run_fliq(dir, &["convert", "wrong.jpg", "--to", "png"]);
    let history = Usage::load_from(&dir.join("fliQ/usage.json"));
    assert_eq!(history.counts.len(), 1);
    assert_eq!(history.counts["webp"].len(), 1);
    assert_eq!(history.counts["webp"]["png"], 3);
}

#[cfg(windows)]
#[test]
fn windowless_worker_counts_detected_sources_once() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    Config {
        notifications: false,
        ..Config::default()
    }
    .save_to(&dir.join("fliQ/config.toml"))
    .unwrap();
    fs::copy("tests/fixtures/sample.webp", dir.join("wrong.png")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_fliqw"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .env("LOCALAPPDATA", dir)
        .env("FLIQ_TEST_SESSION", format!("usage-{}", std::process::id()))
        .args(["convert", "wrong.png", "wrong.png", "--to", "png"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let usage = Usage::load_from(&dir.join("fliQ/usage.json"));
    assert_eq!(usage.counts["webp"]["png"], 1);
}

#[test]
fn cli_adaptive_ordering_promotes_top_target_after_five_uses() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = root.join("tests/fixtures/sample.webp");
    fs::copy(fixture, dir.join("sample.webp")).unwrap();

    for _ in 0..4 {
        run_fliq(dir, &["convert", "sample.webp", "--to", "jpg"]);
    }

    let usage_path = dir.join("fliQ/usage.json");
    let usage = Usage::load_from(&usage_path);
    assert_eq!(usage.counts["webp"]["jpg"], 4);

    let mut config = Config::default();
    let default_targets = [
        Format::Png,
        Format::Jpeg,
        Format::Gif,
        Format::Ico,
        Format::Pdf,
    ];
    let menu = effective_menu(&config, &usage).unwrap();
    assert_eq!(menu["webp"].targets[0], Format::Png);
    assert_eq!(menu["webp"].targets, default_targets);

    run_fliq(dir, &["convert", "sample.webp", "--to", "jpg"]);

    let usage = Usage::load_from(&usage_path);
    assert_eq!(usage.counts["webp"]["jpg"], 5);

    let promoted = [
        Format::Jpeg,
        Format::Png,
        Format::Gif,
        Format::Ico,
        Format::Pdf,
    ];
    let menu = effective_menu(&config, &usage).unwrap();
    assert_eq!(menu["webp"].targets[0], Format::Jpeg);
    assert_eq!(menu["webp"].targets, promoted);

    config.adaptive_ordering = false;
    let menu = effective_menu(&config, &usage).unwrap();
    assert_eq!(menu["webp"].targets[0], Format::Png);
    assert_eq!(menu["webp"].targets, default_targets);
}

#[test]
fn config_custom_formats_and_turkish_locale_propagate_to_macos_and_linux() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();

    let mut config = Config {
        language: "tr".into(),
        adaptive_ordering: true,
        ..Config::default()
    };
    let custom = vec!["ico".into(), "png".into()];
    config.formats.insert("webp".into(), custom);

    let config_path = dir.join("fliQ/config.toml");
    config.save_to(&config_path).unwrap();
    let loaded = Config::load_from(&config_path, |msg| panic!("{msg}"));
    assert_eq!(loaded, config);

    let menu = effective_menu(&loaded, &Usage::default()).unwrap();
    assert_eq!(menu["webp"].targets, [Format::Ico, Format::Png]);
    let translator = Translator::new(&loaded.language);
    assert_eq!(translator.locale(), "tr");

    let exe = Path::new("/usr/local/bin/fliq");

    // macOS Finder Quick Actions
    let services_dir = dir.join("Services");
    let unrelated_wf = services_dir.join("User Custom.workflow/Contents");
    fs::create_dir_all(&unrelated_wf).unwrap();
    let unrelated_plist = unrelated_wf.join("Info.plist");
    fs::write(&unrelated_plist, "<plist><dict/></plist>").unwrap();

    let count = macos::register_in(&services_dir, exe, &menu, &translator).unwrap();
    assert!(count > 0);

    let tr_bundles = [
        "fliQ - PNG biçimine dönüştür.workflow",
        "fliQ - Sıkıştır.workflow",
        "fliQ - Boyutlandır.workflow",
        "fliQ - Hedef boyuta sıkıştır.workflow",
        "fliQ - PDF olarak birleştir.workflow",
    ];
    for name in tr_bundles {
        let contents = services_dir.join(name).join("Contents");
        let plist_path = contents.join("Info.plist");
        let wflow_path = contents.join("document.wflow");
        let plist = fs::read_to_string(plist_path).unwrap();
        let wflow = fs::read_to_string(wflow_path).unwrap();
        assert!(plist.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(plist.contains("<key>FliqManaged</key>"));
        assert!(plist.trim_end().ends_with("</plist>"));
        assert!(wflow.contains("com.apple.Automator.servicesMenu"));
    }

    let png_wf = services_dir.join("fliQ - PNG biçimine dönüştür.workflow");
    let png_path = png_wf.join("Contents/Info.plist");
    let png_plist = fs::read_to_string(png_path).unwrap();
    assert!(png_plist.contains("<string>org.webmproject.webp</string>"));

    let ico_wf = services_dir.join("fliQ - ICO biçimine dönüştür.workflow");
    let ico_path = ico_wf.join("Contents/Info.plist");
    let ico_plist = fs::read_to_string(ico_path).unwrap();
    assert!(ico_plist.contains("<string>org.webmproject.webp</string>"));

    let jpg_wf = services_dir.join("fliQ - JPG biçimine dönüştür.workflow");
    let jpg_path = jpg_wf.join("Contents/Info.plist");
    let jpg_plist = fs::read_to_string(jpg_path).unwrap();
    assert!(!jpg_plist.contains("<string>org.webmproject.webp</string>"));

    let removed = macos::unregister_in(&services_dir).unwrap();
    assert!(removed > 0);
    for name in tr_bundles {
        assert!(!services_dir.join(name).exists(), "{name}");
    }
    assert!(unrelated_plist.is_file());

    // Linux Nautilus, KDE Plasma, and Nemo integrations
    let data_dir = dir.join("share");
    let user_nautilus = data_dir.join("nautilus/scripts/fliQ/user-script");
    let user_other = data_dir.join("nautilus/scripts/Other");
    let user_kde = data_dir.join("kio/servicemenus/user.desktop");
    let user_nemo = data_dir.join("nemo/actions/user.nemo_action");
    let user_files = [user_nautilus, user_other, user_kde, user_nemo];
    for path in &user_files {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "#!/bin/sh\necho keep\n").unwrap();
    }

    let count = linux::register_in(&data_dir, exe, &menu, &translator).unwrap();
    assert!(count > 0);

    let nautilus_dir = data_dir.join("nautilus/scripts/fliQ");
    let tr_scripts = [
        "PNG biçimine dönüştür",
        "ICO biçimine dönüştür",
        "Sıkıştır",
        "Boyutlandır",
        "Hedef boyuta sıkıştır",
        "PDF olarak birleştir",
    ];
    for name in tr_scripts {
        let script = fs::read_to_string(nautilus_dir.join(name)).unwrap();
        assert!(script.starts_with("#!/bin/sh\n# fliq-managed\n"));
    }

    let kde_path = data_dir.join("kio/servicemenus/fliq.desktop");
    let kde = fs::read_to_string(&kde_path).unwrap();
    assert!(kde.lines().any(|l| l == "X-KDE-Submenu=fliQ"));
    assert!(kde.lines().any(|l| l == "X-Fliq-Managed=true"));
    assert!(kde.lines().any(|l| l == "Name=PNG biçimine dönüştür"));
    assert!(kde.lines().any(|l| l == "Name=Sıkıştır"));
    assert!(kde.lines().any(|l| l == "Name=PDF olarak birleştir"));

    let nemo_dir = data_dir.join("nemo/actions");
    let png_action = nemo_dir.join("fliq-to-png.nemo_action");
    let nemo_png = fs::read_to_string(&png_action).unwrap();
    assert!(nemo_png.lines().any(|l| l == "Name=PNG biçimine dönüştür"));
    let png_exts = nemo_png
        .lines()
        .find_map(|l| l.strip_prefix("Extensions="))
        .unwrap();
    assert!(png_exts.split(';').any(|e| e == "webp"));

    let ico_action = nemo_dir.join("fliq-to-ico.nemo_action");
    let nemo_ico = fs::read_to_string(&ico_action).unwrap();
    assert!(nemo_ico.lines().any(|l| l == "Name=ICO biçimine dönüştür"));
    let ico_exts = nemo_ico
        .lines()
        .find_map(|l| l.strip_prefix("Extensions="))
        .unwrap();
    assert!(ico_exts.split(';').any(|e| e == "webp"));

    let jpg_action = nemo_dir.join("fliq-to-jpg.nemo_action");
    let nemo_jpg = fs::read_to_string(&jpg_action).unwrap();
    let jpg_exts = nemo_jpg
        .lines()
        .find_map(|l| l.strip_prefix("Extensions="))
        .unwrap();
    assert!(!jpg_exts.split(';').any(|e| e == "webp"));

    let compress_action = nemo_dir.join("fliq-compress.nemo_action");
    let nemo_compress = fs::read_to_string(&compress_action).unwrap();
    assert!(nemo_compress.lines().any(|l| l == "Name=Sıkıştır"));

    let removed = linux::unregister_in(&data_dir).unwrap();
    assert!(removed > 0);
    for name in tr_scripts {
        assert!(!nautilus_dir.join(name).exists(), "{name}");
    }
    assert!(!kde_path.exists());
    assert!(!png_action.exists());
    assert!(!ico_action.exists());
    assert!(!jpg_action.exists());
    assert!(!compress_action.exists());
    for path in &user_files {
        assert!(path.is_file(), "{}", path.display());
    }
}

#[test]
fn packaging_and_settings_assets_are_present_and_well_formed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));

    let adr_path = root.join("docs/adr/0001-macos-finder-integration.md");
    let adr = fs::read_to_string(adr_path).unwrap();
    assert!(adr.contains("Finder Quick Action"));
    assert!(adr.contains("Finder Sync Extension"));
    assert!(adr.contains("FIFinderSync"));

    let tauri_path = root.join("fliq-settings/tauri.conf.json");
    let tauri_raw = fs::read_to_string(tauri_path).unwrap();
    let tauri: Value = serde_json::from_str(&tauri_raw).unwrap();
    assert_eq!(tauri["build"]["frontendDist"].as_str(), Some("ui"));
    assert_eq!(tauri["app"]["withGlobalTauri"].as_bool(), Some(true));
    assert_eq!(tauri["app"]["windows"][0]["dragDropEnabled"], false);

    let cap_path = root.join("fliq-settings/capabilities/default.json");
    let cap_raw = fs::read_to_string(cap_path).unwrap();
    let cap: Value = serde_json::from_str(&cap_raw).unwrap();
    let perms = cap["permissions"].as_array().unwrap();
    assert!(perms.iter().any(|p| p == "core:default"));

    let shell_scripts = [
        "packaging/linux/deb/build-deb.sh",
        "packaging/linux/appimage/build-appimage.sh",
        "packaging/linux/appimage/AppRun",
        "packaging/linux/flatpak/build-flatpak.sh",
        "scripts/test-linux-packaging.sh",
    ];
    for rel in shell_scripts {
        let raw = fs::read_to_string(root.join(rel)).unwrap();
        assert!(!raw.trim().is_empty(), "{rel}");
        assert!(raw.contains('\n'), "{rel}");
        assert!(!raw.contains("\r\n"), "{rel} must use LF line endings");
    }

    let manifests = [
        "packaging/linux/flatpak/io.github.regexbaba.fliQ.yml",
        "packaging/linux/flatpak/io.github.regexbaba.fliQ.metainfo.xml",
    ];
    for rel in manifests {
        let raw = fs::read_to_string(root.join(rel)).unwrap();
        assert!(!raw.trim().is_empty(), "{rel}");
    }
}
