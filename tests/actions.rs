use img_parts::{
    jpeg::{markers, JpegSegment},
    png::PngChunk,
    riff::{RiffChunk, RiffContent},
    webp::WebP,
    Bytes, DynImage, ImageEXIF, ImageICC,
};
use std::{fs, path::Path, process::Command};

fn cli(dir: &Path, args: &[&str]) -> String {
    let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .env("FLIQ_TEST_SESSION", "cli")
        .env("LOCALAPPDATA", dir)
        .args(args)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    String::from_utf8(result.stdout).unwrap()
}

fn metadata_fixture(ext: &str) -> Bytes {
    let data = fs::read(format!("tests/fixtures/sample.{ext}")).unwrap();
    let mut img = DynImage::from_bytes(data.into()).unwrap().unwrap();
    // Little-endian TIFF. Orientation 6 and a GPS IFD pointer at offset 38.
    let mut exif=b"II\x2a\0\x08\0\0\0\x02\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\x25\x88\x04\0\x01\0\0\0\x26\0\0\0\0\0\0\0".to_vec();
    exif.extend_from_slice(b"\x01\0\0\0\x01\0\x04\0\0\0\x02\x03\0\0\0\0\0\0");
    img.set_exif(Some(exif.into()));
    img.set_icc_profile(Some(Bytes::from_static(b"profile-preservation-check")));
    let mut xmp = b"http://ns.adobe.com/xap/1.0/\0private-location".to_vec();
    xmp.resize(4096, b' ');
    match &mut img {
        DynImage::Jpeg(jpeg) => {
            jpeg.segments_mut()
                .insert(1, JpegSegment::new_with_contents(markers::APP1, xmp.into()));
            jpeg.segments_mut().insert(
                1,
                JpegSegment::new_with_contents(
                    markers::APP13,
                    Bytes::from_static(b"Photoshop 3.0\0private-location"),
                ),
            );
        }
        DynImage::Png(png) => {
            let mut text = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
            text.extend_from_slice(&xmp);
            png.chunks_mut()
                .insert(1, PngChunk::new(*b"iTXt", text.into()));
            // Looks like a legacy colour profile, but can hold any text.
            let text = Bytes::from_static(b"Raw profile type icc\0private-location");
            png.chunks_mut().insert(1, PngChunk::new(*b"tEXt", text));
        }
        DynImage::WebP(webp) => {
            webp.chunks_mut()
                .push(RiffChunk::new(*b"XMP ", RiffContent::Data(xmp.into())));
            let header = webp
                .chunks_mut()
                .iter_mut()
                .find(|chunk| chunk.id() == *b"VP8X")
                .unwrap();
            let mut data = header.content().data().unwrap().to_vec();
            data[0] |= 0x04;
            *header.content_mut() = RiffContent::Data(data.into());
        }
    }
    img.encoder().bytes()
}

#[test]
fn strip_removes_gps_xmp_iptc_preserves_pixels_and_icc() {
    let dir = tempfile::tempdir().unwrap();
    for ext in ["jpg", "png", "webp"] {
        let bytes = metadata_fixture(ext);
        let input = format!("photo.{ext}");
        fs::write(dir.path().join(&input), &bytes).unwrap();
        let before = DynImage::from_bytes(bytes.clone()).unwrap().unwrap();
        assert!(before.exif().unwrap().windows(2).any(|w| w == b"\x25\x88"));
        cli(dir.path(), &["strip", &input]);
        let clean = fs::read(dir.path().join(format!("photo-clean.{ext}"))).unwrap();
        assert_eq!(fs::read(dir.path().join(input)).unwrap(), bytes);
        assert!(!clean.windows(16).any(|w| w == b"private-location"));
        assert_eq!(
            image::load_from_memory(&bytes).unwrap().into_rgba8(),
            image::load_from_memory(&clean).unwrap().into_rgba8()
        );
        let after = DynImage::from_bytes(clean.into()).unwrap().unwrap();
        // Only the orientation stays, or the photo would turn on its side.
        let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        assert_eq!(after.exif().unwrap()[..], exif[..]);
        assert_eq!(after.icc_profile().unwrap(), before.icc_profile().unwrap());
        if let DynImage::WebP(w) = after {
            let flags = w.chunk_by_id(*b"VP8X").unwrap().content().data().unwrap()[0];
            assert_eq!(flags & 0x2c, 0x28);
        }
    }
}

#[test]
fn strip_keeps_every_orientation_and_adds_none() {
    use image::{metadata::Orientation, ImageDecoder, ImageReader};
    let dir = tempfile::tempdir().unwrap();
    for ext in ["jpg", "png", "webp"] {
        for value in 1..=8u8 {
            let mut img = DynImage::from_bytes(metadata_fixture(ext))
                .unwrap()
                .unwrap();
            let mut exif = img.exif().unwrap().to_vec();
            exif[18] = value;
            img.set_exif(Some(exif.into()));
            let input = format!("{value}.{ext}");
            fs::write(dir.path().join(&input), img.encoder().bytes()).unwrap();
            cli(dir.path(), &["strip", &input]);
            let output = dir.path().join(format!("{value}-clean.{ext}"));
            let clean = DynImage::from_bytes(fs::read(&output).unwrap().into()).unwrap();
            assert_eq!(clean.unwrap().exif().is_none(), value == 1);
            let mut decoder = ImageReader::open(output).unwrap().into_decoder().unwrap();
            let expected = Orientation::from_exif(value).unwrap();
            assert_eq!(decoder.orientation().unwrap(), expected, "{input}");
        }
    }
}

#[test]
fn compression_is_smaller_or_skipped() {
    let dir = tempfile::tempdir().unwrap();
    for ext in ["jpg", "png", "webp"] {
        let bytes = metadata_fixture(ext);
        let input = format!("photo.{ext}");
        fs::write(dir.path().join(&input), &bytes).unwrap();
        cli(dir.path(), &["compress", &input]);
        let output = fs::read(dir.path().join(format!("photo-compressed.{ext}"))).unwrap();
        assert!(output.len() * 100 <= bytes.len() * 97);
        assert_eq!(fs::read(dir.path().join(input)).unwrap(), bytes);
        let decoded = image::load_from_memory(&output).unwrap();
        match ext {
            "jpg" => assert_eq!((decoded.width(), decoded.height()), (16, 32)),
            "png" => assert_eq!(
                decoded.into_rgba8(),
                image::load_from_memory(&bytes).unwrap().into_rgba8()
            ),
            "webp" => assert!(WebP::from_bytes(output.into()).unwrap().has_chunk(*b"VP8L")),
            _ => unreachable!(),
        }
    }
    let mut current = "photo-compressed.png".to_string();
    for _ in 0..4 {
        let result = cli(dir.path(), &["compress", &current]);
        let next = current.replace(".png", "-compressed.png");
        if result.contains("already optimised") {
            assert!(!dir.path().join(next).exists());
            return;
        }
        current = next;
    }
    panic!("expected PNG optimisation to converge");
}

#[test]
fn icon_has_four_frames_and_preserves_padding() {
    let dir = tempfile::tempdir().unwrap();
    fs::copy("tests/fixtures/sample.png", dir.path().join("input.png")).unwrap();
    cli(dir.path(), &["convert", "input.png", "--to", "ico"]);
    let icon = ico::IconDir::read(fs::File::open(dir.path().join("input.ico")).unwrap()).unwrap();
    assert_eq!(icon.entries().len(), 4);
    for (entry, size) in icon.entries().iter().zip([16, 32, 48, 256]) {
        assert_eq!((entry.width(), entry.height()), (size, size));
        assert_eq!(entry.decode().unwrap().rgba_data()[3], 0);
        if size == 256 {
            assert!(entry.is_png());
        }
    }
}

#[test]
fn settings_apply_to_cli_and_collisions() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    fs::create_dir(folder.join("fliQ")).unwrap();
    fs::write(
        folder.join("fliQ/config.toml"),
        "webp_lossless=true\njpeg_quality=-7\nmax_threads=1",
    )
    .unwrap();
    fs::copy("tests/fixtures/sample.png", folder.join("my file.png")).unwrap();
    cli(folder, &["convert", "my file.png", "--to", "webp"]);
    assert!(
        WebP::from_bytes(fs::read(folder.join("my file.webp")).unwrap().into())
            .unwrap()
            .has_chunk(*b"VP8L")
    );
    assert!(fs::read_to_string(folder.join("fliQ/logs/fliq.log"))
        .unwrap()
        .contains("invalid jpeg_quality"));
    fs::write(folder.join("my file-clean.png"), b"keep").unwrap();
    cli(folder, &["strip", "my file.png"]);
    assert!(folder.join("my file-clean (1).png").exists());
    assert_eq!(fs::read(folder.join("my file-clean.png")).unwrap(), b"keep");
}

#[test]
fn windowed_actions_report_from_the_expected_workers_without_notifications() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    fs::create_dir(folder.join("fliQ")).unwrap();
    fs::write(
        folder.join("fliQ/config.toml"),
        "notifications = false\nmax_threads = 1",
    )
    .unwrap();
    fs::write(folder.join("a.png"), metadata_fixture("png")).unwrap();
    let session = format!("actions-{}", std::process::id());
    let spawn = |verb: &str| {
        Command::new(env!("CARGO_BIN_EXE_fliqw"))
            .current_dir(folder)
            .env("APPDATA", folder)
            .env("LOCALAPPDATA", folder)
            .env("FLIQ_TEST_SESSION", &session)
            .args([verb, "a.png"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let workers = [spawn("compress"), spawn("strip")];
    let mut reporting = 0;
    for worker in workers {
        let result = worker.wait_with_output().unwrap();
        assert!(result.status.success());
        reporting += usize::from(!result.stdout.is_empty());
    }
    // Only Windows sends both actions to a single named-pipe worker.
    assert_eq!(reporting, if cfg!(windows) { 1 } else { 2 });
    assert!(folder.join("a-clean.png").exists());
    assert!(folder.join("a-compressed.png").exists());
    assert!(!folder.join("fliQ/logs/fliq.log").exists());
}

#[test]
fn lossy_webp_stays_lossy_and_repeated_compression_does_not_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.webp");
    let rgba = image::open("tests/fixtures/sample.png")
        .unwrap()
        .into_rgba8();
    let lossy = webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height())
        .encode_simple(false, 95.0)
        .unwrap();
    let mut webp = WebP::from_bytes(lossy.to_vec().into()).unwrap();
    webp.set_exif(Some(vec![1; 4096].into()));
    fs::write(&input, webp.encoder().bytes()).unwrap();
    fs::write(dir.path().join("a-compressed.webp"), b"old").unwrap();
    cli(dir.path(), &["compress", "a.webp"]);
    let bytes = fs::read(dir.path().join("a-compressed (1).webp")).unwrap();
    assert!(WebP::from_bytes(bytes.into()).unwrap().has_chunk(*b"VP8 "));
    assert_eq!(
        fs::read(dir.path().join("a-compressed.webp")).unwrap(),
        b"old"
    );
}

#[test]
fn web_profile_clears_metadata_after_orientation_and_keeps_original() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = metadata_fixture("jpg");
    let input = dir.path().join("photo.jpg");
    fs::write(&input, &bytes).unwrap();
    let (w, h) = image::image_dimensions(&input).unwrap();
    cli(dir.path(), &["profile", "--id", "web", "photo.jpg"]);
    let output = dir.path().join("photo-web.webp");
    assert_eq!(image::image_dimensions(&output).unwrap(), (h, w));
    assert_eq!(fs::read(input).unwrap(), bytes);
    let clean = fs::read(output).unwrap();
    assert!(!clean.windows(16).any(|w| w == b"private-location"));
    let after = DynImage::from_bytes(clean.into()).unwrap().unwrap();
    assert!(after.exif().is_none() && after.icc_profile().is_none());
}

#[test]
fn still_operations_keep_display_p3_and_count_it_in_the_cap() {
    let profile = Bytes::from(moxcms::ColorProfile::new_display_p3().encode().unwrap());
    for ext in ["jpg", "png", "webp"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut img = DynImage::from_bytes(metadata_fixture(ext))
            .unwrap()
            .unwrap();
        img.set_icc_profile(Some(profile.clone()));
        let name = format!("photo.{ext}");
        fs::write(root.join(&name), img.encoder().bytes()).unwrap();
        for (mut command, suffix) in [
            (vec!["compress"], "compressed"),
            (vec!["resize", "--size", "50%"], "resized"),
            (vec!["fit-size", "--kb", "4"], "fitted"),
            (vec!["profile", "--id", "web"], "web"),
        ] {
            command.push(&name);
            cli(root, &command);
            let out = if suffix == "web" { "webp" } else { ext };
            let path = root.join(format!("photo-{suffix}.{out}"));
            let data = fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            if suffix == "fitted" {
                assert!(data.len() <= 4000);
            }
            let img = DynImage::from_bytes(data.into()).unwrap().unwrap();
            assert_eq!(img.icc_profile().as_ref(), Some(&profile), "{path:?}");
            image::open(path).unwrap();
        }
    }
}
