use fliq::{
    convert::image::{convert, ImageOptions},
    formats::Format::*,
};
use image::{
    codecs::png::PngEncoder, DynamicImage, ImageDecoder, ImageEncoder, ImageReader, Rgba, RgbaImage,
};
use moxcms::{ColorProfile, Layout};
use std::{fs, path::Path};

fn png(path: &Path, image: &DynamicImage, profile: Option<Vec<u8>>) {
    let mut encoder = PngEncoder::new(fs::File::create(path).unwrap());
    if let Some(data) = profile {
        encoder.set_icc_profile(data).unwrap();
    }
    image.write_with_encoder(encoder).unwrap();
}

fn profile(path: &Path) -> Option<Vec<u8>> {
    if path.extension().unwrap() == "tiff" {
        return image::codecs::tiff::TiffDecoder::new(std::io::BufReader::new(
            fs::File::open(path).unwrap(),
        ))
        .unwrap()
        .icc_profile()
        .unwrap();
    }
    ImageReader::open(path)
        .unwrap()
        .into_decoder()
        .unwrap()
        .icc_profile()
        .unwrap()
}

fn sample(alpha: u8) -> DynamicImage {
    RgbaImage::from_pixel(32, 32, Rgba([200, 100, 80, alpha])).into()
}

#[test]
fn tagged_formats_round_trip_and_preserve_alpha() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.png");
    let p3 = ColorProfile::new_display_p3().encode().unwrap();
    let image = sample(127);
    png(&path, &image, Some(p3.clone()));
    for (target, lossless) in [(Jpeg, false), (Tiff, false), (Webp, true), (Webp, false)] {
        let options = ImageOptions {
            webp_lossless: lossless,
            ..Default::default()
        };
        let result = convert(&path, target, &options).unwrap();
        let back = convert(&result, Png, &options).unwrap();
        for file in [result, back] {
            assert_eq!(profile(&file).as_ref(), Some(&p3), "{file:?}");
            let pixels = image::open(file).unwrap().into_rgba8();
            if target != Jpeg {
                assert_eq!(pixels.get_pixel(0, 0)[3], 127);
            }
            if target == Tiff || lossless {
                assert_eq!(&pixels, image.as_rgba8().unwrap());
            }
        }
    }
}

#[test]
fn untagged_formats_convert_to_srgb() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.png");
    let p3 = ColorProfile::new_display_p3();
    let transform = p3
        .create_transform_8bit(
            Layout::Rgb,
            &ColorProfile::new_srgb(),
            Layout::Rgb,
            Default::default(),
        )
        .unwrap();
    let mut expected = [0; 3];
    transform.transform(&[200, 100, 80], &mut expected).unwrap();
    assert_ne!(expected, [200, 100, 80]);
    for target in [Bmp, Ico, Gif] {
        let alpha = if target == Gif { 255 } else { 127 };
        png(&path, &sample(alpha), Some(p3.encode().unwrap()));
        let result = convert(&path, target, &ImageOptions::default()).unwrap();
        let pixels = image::open(result).unwrap().into_rgba8();
        let pixel = pixels.get_pixel(12, 12);
        assert_eq!(pixel[3], alpha);
        // Resizing weights the colour of a translucent pixel by its alpha, which
        // can round it to the next of 256 steps.
        let allowed = u8::from(target == Ico);
        for (actual, expected) in pixel.0.iter().zip(expected) {
            assert!(
                actual.abs_diff(expected) <= allowed,
                "{target:?}: {pixel:?}"
            );
        }
    }
}

#[test]
fn ignored_profiles_leave_encoded_bytes_identical() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.png");
    let encode = |data| {
        png(&path, &sample(255), data);
        fs::read(convert(&path, Jpeg, &ImageOptions::default()).unwrap()).unwrap()
    };
    let plain = encode(None);
    let mut gray = ColorProfile::new_display_p3().encode().unwrap();
    let mut damaged = gray.clone();
    gray[16..20].copy_from_slice(b"GRAY");
    damaged[3] ^= 1;
    let mut large = ColorProfile::new_display_p3().encode().unwrap();
    let size = 4 * 1024 * 1024 + 4u32;
    large.resize(size as usize, 0);
    large[..4].copy_from_slice(&size.to_be_bytes());
    for data in [
        gray,
        damaged,
        large,
        ColorProfile::new_srgb().encode().unwrap(),
    ] {
        assert_eq!(encode(Some(data)), plain);
    }
}

#[test]
fn resize_preserves_16_bit_png_and_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.png");
    let adobe = ColorProfile::new_adobe_rgb().encode().unwrap();
    let image = DynamicImage::ImageRgba16(image::ImageBuffer::from_pixel(
        32,
        32,
        Rgba([50001, 20000, 9000, 32000]),
    ));
    png(&path, &image, Some(adobe.clone()));
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir.path())
        .env("APPDATA", dir.path())
        .env("FLIQ_TEST_SESSION", "cli")
        .env("LOCALAPPDATA", dir.path())
        .args(["resize", "--size", "50%", "input.png"])
        .status()
        .unwrap();
    assert!(status.success());
    let resized = dir.path().join("input-resized.png");
    assert_eq!(profile(&resized), Some(adobe));
    assert_eq!(
        image::open(resized)
            .unwrap()
            .as_rgba16()
            .unwrap()
            .get_pixel(0, 0)[0],
        50001
    );
}
