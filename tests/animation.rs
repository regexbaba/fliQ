use image::{
    codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
    metadata::LoopCount,
    AnimationDecoder, Frame, Rgba, RgbaImage,
};
use img_parts::{png::PngChunk, DynImage, ImageEXIF};
use std::{fs, io::Cursor, path::Path, process::Command};

/// Run the console converter and return its standard error output.
fn run(dir: &Path, args: &[&str], success: bool) -> String {
    let result = Command::new(env!("CARGO_BIN_EXE_fliq"))
        .current_dir(dir)
        .env("APPDATA", dir)
        .env("FLIQ_TEST_SESSION", "cli")
        .env("LOCALAPPDATA", dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(result.status.success(), success, "{result:?}");
    String::from_utf8(result.stderr).unwrap()
}

fn animated_png(path: &Path) {
    let data = fs::read("tests/fixtures/sample.png").unwrap();
    let Some(DynImage::Png(mut png)) = DynImage::from_bytes(data.into()).unwrap() else {
        panic!("expected a PNG fixture");
    };
    png.set_exif(None);
    let pixels = png.chunks().iter().position(|c| c.kind() == *b"IDAT");
    let mut header = vec![0; 4];
    header.extend(32u32.to_be_bytes());
    header.extend(16u32.to_be_bytes());
    header.extend([0; 8]);
    header.extend([0, 1, 0, 10, 0, 0]);
    let mut second = header.clone();
    second[3] = 1;
    let mut data = 2u32.to_be_bytes().to_vec();
    for chunk in png.chunks().iter().filter(|c| c.kind() == *b"IDAT") {
        data.extend_from_slice(chunk.contents());
    }
    let start = pixels.unwrap();
    let end = png.chunks().len() - 1;
    let chunks = png.chunks_mut();
    chunks.insert(end, PngChunk::new(*b"fdAT", data.into()));
    chunks.insert(end, PngChunk::new(*b"fcTL", second.into()));
    chunks.insert(start, PngChunk::new(*b"fcTL", header.into()));
    let frames = [0, 0, 0, 2, 0, 0, 0, 0].to_vec();
    chunks.insert(start, PngChunk::new(*b"acTL", frames.into()));
    fs::write(path, png.encoder().bytes()).unwrap();
}

fn animated_webp(path: &Path) {
    let config = webp::WebPConfig::new().unwrap();
    let mut encoder = webp::AnimEncoder::new(32, 16, &config);
    let frames = [[200u8, 30, 0, 255], [0, 30, 200, 255]].map(|color| color.repeat(32 * 16));
    for (index, frame) in frames.iter().enumerate() {
        encoder.add_frame(webp::AnimFrame::from_rgba(
            frame,
            32,
            16,
            index as i32 * 100,
        ));
    }
    fs::write(path, &*encoder.encode()).unwrap();
}

#[test]
fn every_animated_source_warns_once_and_still_images_stay_quiet() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::copy("tests/fixtures/sample.gif", dir.join("a.gif")).unwrap();
    animated_png(&dir.join("b.png"));
    animated_webp(&dir.join("c.webp"));
    fs::copy("tests/fixtures/sample.webp", dir.join("still.webp")).unwrap();
    fs::copy("tests/fixtures/sample.png", dir.join("still.png")).unwrap();
    for to in ["jpg", "ico", "pdf"] {
        let files = ["a.gif", "b.png", "c.webp", "still.webp", "still.png"];
        let errors = run(dir, &[&["convert", "--to", to][..], &files].concat(), true);
        let expected = files[..3]
            .iter()
            .map(|f| format!("warning: {f}: animated image, only the first frame was converted"));
        assert!(errors.lines().eq(expected), "{to}: {errors}");
    }
    let frame = image::open(dir.join("c.jpg")).unwrap().into_rgb8();
    assert!(frame.get_pixel(16, 8)[0] > 150 && frame.get_pixel(16, 8)[2] < 60);
    // Nothing is written for a matching format, so nothing is lost.
    assert_eq!(run(dir, &["convert", "--to", "gif", "a.gif"], true), "");
}

#[test]
fn a_combined_pdf_reports_how_many_animations_it_flattened() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::copy("tests/fixtures/sample.png", dir.join("still.png")).unwrap();
    assert_eq!(run(dir, &["combine-pdf", "still.png"], true), "");
    animated_png(&dir.join("b.png"));
    animated_webp(&dir.join("c.webp"));
    let errors = run(dir, &["combine-pdf", "still.png", "b.png", "c.webp"], true);
    assert_eq!(
        errors.trim_end(),
        "warning: 2 animated files kept only their first frame"
    );
}

#[test]
fn other_actions_keep_every_frame_or_refuse() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    animated_png(&dir.join("b.png"));
    animated_webp(&dir.join("c.webp"));
    for args in [
        &["resize", "--size", "50%"][..],
        &["fit-size", "--kb", "1"],
        &["profile", "--id", "web"],
    ] {
        let errors = run(dir, &[args, &["b.png", "c.webp"]].concat(), false);
        assert_eq!(
            errors.matches("without losing frames").count(),
            2,
            "{errors}"
        );
    }
    run(dir, &["compress", "c.webp"], false);
    run(dir, &["strip", "b.png", "c.webp"], true);
    let clean = fs::read(dir.join("b-clean.png")).unwrap();
    assert!(clean.windows(4).any(|kind| kind == b"fdAT"));
    let clean = fs::read(dir.join("c-clean.webp")).unwrap();
    assert_eq!(clean.windows(4).filter(|kind| kind == b"ANMF").count(), 2);
    let mut files: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files, ["b-clean.png", "b.png", "c-clean.webp", "c.webp"]);
}

/// A square that moves over a transparent background, disappears once and
/// comes back over an opaque one. Three runs in total.
fn moving_gif(path: &Path) -> Vec<RgbaImage> {
    let mut frames = Vec::new();
    for step in 0..6u32 {
        frames.push(RgbaImage::from_fn(40, 24, |x, y| {
            let square = x / 8 == step && (8..16).contains(&y) && step != 3;
            match (square, step > 3) {
                (true, _) => Rgba([220, 40 + step as u8, 10, 255]),
                (_, true) => Rgba([x as u8, 90, 200, 255]),
                _ => Rgba([0; 4]),
            }
        }));
    }
    let mut encoder = gif::Encoder::new(fs::File::create(path).unwrap(), 40, 24, &[]).unwrap();
    encoder.set_repeat(gif::Repeat::Finite(2)).unwrap();
    for (index, frame) in frames.iter().enumerate() {
        let mut frame = gif::Frame::from_rgba(40, 24, &mut frame.clone().into_raw());
        frame.delay = 7 + index as u16;
        frame.dispose = gif::DisposalMethod::Background;
        encoder.write_frame(&frame).unwrap();
    }
    frames
}

/// Every composited frame, its duration in milliseconds and the total runs.
fn play(path: &Path) -> (Vec<(RgbaImage, u32)>, u32) {
    let file = || Cursor::new(fs::read(path).unwrap());
    let runs = |count| match count {
        LoopCount::Infinite => 0,
        LoopCount::Finite(n) => n.get(),
    };
    let (frames, plays) = match path.extension().unwrap().to_str().unwrap() {
        "gif" => {
            let mut reader = gif::Decoder::new(file()).unwrap();
            reader.next_frame_info().unwrap();
            let plays = match reader.repeat() {
                gif::Repeat::Infinite => 0,
                gif::Repeat::Finite(n) => u32::from(n) + 1,
            };
            (GifDecoder::new(file()).unwrap().into_frames(), plays)
        }
        "webp" => {
            let decoder = WebPDecoder::new(file()).unwrap();
            let plays = runs(decoder.loop_count());
            (decoder.into_frames(), plays)
        }
        _ => {
            let decoder = PngDecoder::new(file()).unwrap().apng().unwrap();
            let plays = runs(decoder.loop_count());
            (decoder.into_frames(), plays)
        }
    };
    let show = |frame: Frame| {
        let (ms, parts) = frame.delay().numer_denom_ms();
        (frame.into_buffer(), ms / parts)
    };
    let frames = frames.collect_frames().unwrap();
    (frames.into_iter().map(show).collect(), plays)
}

fn assert_same(path: &Path, expected: &[RgbaImage], tolerance: u8) {
    let (frames, plays) = play(path);
    assert_eq!(plays, 3, "{}", path.display());
    let times: Vec<_> = frames.iter().map(|(_, ms)| *ms).collect();
    assert_eq!(times, [70, 80, 90, 100, 110, 120], "{}", path.display());
    for (index, ((frame, _), expected)) in frames.iter().zip(expected).enumerate() {
        for (x, y, pixel) in expected.enumerate_pixels() {
            let found = frame.get_pixel(x, y);
            let place = format!("{} frame {index} at {x},{y}", path.display());
            assert_eq!(found[3], pixel[3], "{place}");
            let gap = (0..3).map(|c| found[c].abs_diff(pixel[c])).max();
            assert!(
                pixel[3] == 0 || gap.unwrap() <= tolerance,
                "{place}: {found:?}"
            );
        }
    }
}

#[test]
fn animated_formats_keep_frames_timing_transparency_and_repeats() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::create_dir(dir.join("fliQ")).unwrap();
    fs::write(dir.join("fliQ/config.toml"), "webp_lossless = true\n").unwrap();
    let expected = moving_gif(&dir.join("a.gif"));
    assert_same(&dir.join("a.gif"), &expected, 0);
    let names = |from: &str, to: &str| (format!("{from}.{to}"), dir.join(format!("{from}.{to}")));
    // Each result becomes the source of the next conversion.
    for (from, to) in [
        ("gif", "webp"),
        ("webp", "png"),
        ("png", "gif"),
        ("gif", "png"),
        ("png", "webp"),
        ("webp", "gif"),
    ] {
        let (source, path) = names("a", from);
        let work = dir.join(format!("{from}-{to}"));
        fs::create_dir(&work).unwrap();
        fs::copy(&path, work.join(&source)).unwrap();
        let input = format!("{from}-{to}/{source}");
        assert_eq!(run(dir, &["convert", "--to", to, &input], true), "");
        let output = work.join(format!("a.{to}"));
        assert_same(&output, &expected, 0);
        fs::copy(output, dir.join(format!("a.{to}"))).unwrap();
    }
}

#[test]
fn fractional_and_very_long_delays_keep_their_length() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let write = |name: &str, delays: &[(u16, u16)]| {
        let file = fs::File::create(dir.join(name)).unwrap();
        let mut encoder = png::Encoder::new(file, 8, 8);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_animated(delays.len() as u32, 0).unwrap();
        encoder.set_frame_delay(delays[0].0, delays[0].1).unwrap();
        let mut writer = encoder.write_header().unwrap();
        for (index, (num, den)) in delays.iter().enumerate() {
            writer.set_frame_delay(*num, *den).unwrap();
            let pixels = [index as u8 * 4, 90, 10, 255].repeat(64);
            writer.write_image_data(&pixels).unwrap();
        }
        writer.finish().unwrap();
    };
    let times = |name: &str| -> Vec<u32> {
        let (frames, _) = play(&dir.join(name));
        frames.into_iter().map(|(_, ms)| ms).collect()
    };
    write("smooth.png", &[(1, 60); 60]);
    run(dir, &["convert", "--to", "webp", "smooth.png"], true);
    let smooth = times("smooth.webp");
    assert!(
        (999..=1000).contains(&smooth.iter().sum::<u32>()),
        "{smooth:?}"
    );
    write("long.png", &[(6599, 100), (1, 1)]);
    run(dir, &["convert", "--to", "webp", "long.png"], true);
    fs::rename(dir.join("long.webp"), dir.join("back.webp")).unwrap();
    run(dir, &["convert", "--to", "png", "back.webp"], true);
    assert_eq!(times("back.png"), [65_990, 1000]);
    // GIF cannot hold more than 655.35 seconds in one frame.
    write("huge.png", &[(700, 1), (1, 1)]);
    run(dir, &["convert", "--to", "gif", "huge.png"], true);
    assert_eq!(times("huge.gif"), [655_350, 1000]);
}

#[test]
fn lossy_animated_webp_stays_close_to_the_source() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    moving_gif(&dir.join("a.gif"));
    assert_eq!(run(dir, &["convert", "--to", "webp", "a.gif"], true), "");
    let (frames, plays) = play(&dir.join("a.webp"));
    assert_eq!((frames.len(), plays), (6, 3));
    let square = frames[1].0.get_pixel(12, 12);
    assert!(square[0] > 180 && square[2] < 60, "{square:?}");
}

#[test]
fn a_damaged_animation_still_saves_its_first_frame_with_a_warning() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    animated_png(&dir.join("b.png"));
    let data = fs::read(dir.join("b.png")).unwrap();
    let Some(DynImage::Png(mut png)) = DynImage::from_bytes(data.into()).unwrap() else {
        panic!("expected a PNG");
    };
    for chunk in png.chunks_mut().iter_mut() {
        if chunk.kind() == *b"fdAT" {
            *chunk = PngChunk::new(*b"fdAT", vec![0, 0, 0, 2, 1, 2, 3, 4].into());
        }
    }
    fs::write(dir.join("b.png"), png.encoder().bytes()).unwrap();
    assert_eq!(
        run(dir, &["convert", "--to", "webp", "b.png"], true).trim_end(),
        "warning: b.png: animated image, only the first frame was converted"
    );
    assert!(image::open(dir.join("b.webp")).is_ok());
}
