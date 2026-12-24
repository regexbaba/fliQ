#![cfg(windows)]
use fliq::formats::{detect, Format};
use std::{fs, path::Path, process::Command};

#[test]
fn content_and_cache_rejection() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.png");
    fs::copy("tests/fixtures/clip.mkv", &input).unwrap();
    assert_eq!(detect(&input).unwrap(), Format::Mkv);
    let map: serde_json::Value =
        serde_json::from_str(include_str!("../assets/formats.json")).unwrap();
    let bin = dir
        .path()
        .join("fliQ/ffmpeg")
        .join(map["ffmpeg"]["sha256"].as_str().unwrap());
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("ffprobe.exe"), b"not the pinned tool").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .env("LOCALAPPDATA", dir.path())
        .env("APPDATA", dir.path())
        .env("FLIQ_TEST_SESSION", "cli")
        .arg("convert")
        .arg(&input)
        .args(["--to", "mp4"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("SHA-256 mismatch"));
    assert!(!input.with_extension("mp4").exists());
}

fn run(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .env("FLIQ_TEST_SESSION", "cli")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
#[ignore = "requires the pinned video pack installed under LOCALAPPDATA"]
fn real_video_and_audio() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::copy("tests/fixtures/clip.mkv", dir.join("örnek video.mkv")).unwrap();
    let result = run(dir, &["convert", "örnek video.mkv", "--to", "mp4"]);
    assert!(result.contains("remuxed (lossless)"));
    let mp4 = dir.join("örnek video.mp4");
    assert_eq!(detect(&mp4).unwrap(), Format::Mp4);
    run(dir, &["extract-audio", "örnek video.mp4"]);
    for (from, to) in [
        ("mp4", "gif"),
        ("mp4", "webm"),
        ("webm", "mp4"),
        ("mp4", "mov"),
        ("mp3", "wav"),
        ("wav", "flac"),
        ("flac", "ogg"),
        ("ogg", "m4a"),
        ("m4a", "mp3"),
    ] {
        run(
            dir,
            &["convert", &format!("örnek video.{from}"), "--to", to],
        );
        let suffix = if matches!(to, "mp4" | "mp3") {
            " (1)"
        } else {
            ""
        };
        let out = dir.join(format!("örnek video{suffix}.{to}"));
        assert_eq!(detect(&out).unwrap().extension(), to);
    }
    let gif = image::open(dir.join("örnek video.gif")).unwrap();
    assert_eq!(gif.width(), 96);
    assert_eq!(
        fs::read(dir.join("örnek video.mkv")).unwrap(),
        include_bytes!("fixtures/clip.mkv")
    );
}
