use fliq::{
    convert::image::{convert, ImageOptions},
    error::FliqError,
    formats::{detect, Format, Format::*},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn fixture(dir: &Path, source: Format) -> PathBuf {
    let name = format!("sample.{}", source.extension());
    let path = dir.join(&name);
    fs::copy(Path::new("tests/fixtures").join(name), &path).unwrap();
    path
}

#[test]
fn all_source_target_pairs_decode() {
    let formats = [Png, Jpeg, Webp, Gif, Bmp, Tiff, Ico];
    for from in formats {
        let dir = tempfile::tempdir().unwrap();
        let input = fixture(dir.path(), from);
        let original = fs::read(&input).unwrap();
        for to in formats {
            let out = convert(&input, to, &ImageOptions::default())
                .unwrap_or_else(|e| panic!("{from:?} to {to:?}: {e}"));
            assert_eq!(input == out, from == to);
            assert_eq!(detect(&out).unwrap(), to);
            let decoded = image::load_from_memory(&fs::read(&out).unwrap()).unwrap();
            let size = match (from, to) {
                (_, Ico) if from != to => (256, 256),
                (Jpeg, _) if from != to => (16, 32),
                _ => (32, 16),
            };
            assert_eq!(
                (decoded.width(), decoded.height()),
                size,
                "{from:?} to {to:?}"
            );
        }
        assert_eq!(fs::read(input).unwrap(), original);
    }
}

#[test]
fn mislabeled_webp_and_collision() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("örnek.png");
    fs::copy("tests/fixtures/sample.webp", &input).unwrap();
    assert_eq!(detect(&input).unwrap(), Webp);
    let out = convert(&input, Png, &ImageOptions::default()).unwrap();
    assert_eq!(out, dir.path().join("örnek (1).png"));
    assert_eq!(detect(&input).unwrap(), Webp);
    assert_eq!(detect(&out).unwrap(), Png);
}

#[test]
fn orientation_six_rotates_clockwise() {
    let dir = tempfile::tempdir().unwrap();
    let out = convert(&fixture(dir.path(), Jpeg), Png, &ImageOptions::default()).unwrap();
    let png = image::open(out).unwrap().into_rgb8();
    assert_eq!(png.dimensions(), (16, 32));
    assert!(png.get_pixel(8, 24)[0] > 200);
    assert!(png.get_pixel(8, 4)[0] < 10);
}

#[test]
fn alpha_and_icon_padding() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path(), Png);
    let opts = ImageOptions::default();
    let jpg = image::open(convert(&input, Jpeg, &opts).unwrap())
        .unwrap()
        .into_rgb8();
    assert_eq!(jpg.get_pixel(3, 3).0, [255; 3]);
    let ico = image::open(convert(&input, Ico, &opts).unwrap())
        .unwrap()
        .into_rgba8();
    assert_eq!(ico.dimensions(), (256, 256));
    assert_eq!(ico.get_pixel(200, 63)[3], 0);
    assert_eq!(ico.get_pixel(200, 64)[3], 255);
    assert_eq!(ico.get_pixel(200, 192)[3], 0);
}

#[test]
fn webp_modes() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture(dir.path(), Png);
    let mut opts = ImageOptions::default();
    let mode = |input: &Path| {
        let bytes = fs::read(convert(input, Webp, &ImageOptions::default()).unwrap()).unwrap();
        bytes[12..].windows(4).find_map(|b| match b {
            b"VP8 " => Some("lossy"),
            b"VP8L" => Some("lossless"),
            _ => None,
        })
    };
    // The fixture is a flat drawing. A grainy picture follows the setting.
    assert_eq!(mode(&input), Some("lossless"));
    let grainy = dir.path().join("grainy.png");
    image::RgbImage::from_fn(300, 200, |x, y| {
        let grain = (x * 7919 + y * 104_729) % 31;
        image::Rgb([(x / 2 + grain) as u8, (y + grain) as u8, 90 + grain as u8])
    })
    .save(&grainy)
    .unwrap();
    assert_eq!(mode(&grainy), Some("lossy"));
    opts.webp_lossless = true;
    let lossless = convert(&input, Webp, &opts).unwrap();
    assert_eq!(
        image::open(lossless).unwrap().into_rgba8(),
        image::open(input).unwrap().into_rgba8()
    );
}

#[test]
fn unsupported_and_corrupt_files_do_not_create_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bad.txt");
    fs::write(&input, b"text").unwrap();
    assert!(matches!(
        convert(&input, Png, &ImageOptions::default()),
        Err(FliqError::UnsupportedFormat)
    ));
    let broken = input.with_extension("jpg");
    fs::rename(input, &broken).unwrap();
    assert!(convert(&broken, Png, &ImageOptions::default()).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
