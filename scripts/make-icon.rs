use anyhow::{ensure, Result};
use ico::{IconDir, IconDirEntry, IconImage, ResourceType};
use image::imageops::{resize, unsharpen, FilterType};
use std::fs;

const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

fn generate() -> Result<Vec<u8>> {
    let source = image::open("assets/icon.png")?.into_rgba8();
    ensure!(
        source.width() == source.height(),
        "Expected a square Q mark"
    );
    let mut dir = IconDir::new(ResourceType::Icon);
    for size in SIZES {
        let mut pixels = resize(&source, size, size, FilterType::Lanczos3);
        if size <= 32 {
            let sharp = unsharpen(&pixels, 0.7, 3);
            for (pixel, detail) in pixels.pixels_mut().zip(sharp.pixels()) {
                for c in 0..3 {
                    pixel[c] = ((3 * u16::from(pixel[c]) + u16::from(detail[c]) + 2) / 4) as u8;
                }
            }
        }
        let image = IconImage::from_rgba_data(size, size, pixels.into_raw());
        dir.add_entry(IconDirEntry::encode(&image)?);
    }
    let mut data = Vec::new();
    dir.write(&mut data)?;
    Ok(data)
}

fn main() -> Result<()> {
    if let Some(dir) = std::env::args_os().nth(1) {
        let dir = std::path::PathBuf::from(dir);
        let source = image::open("assets/icon.png")?;
        fs::create_dir_all(&dir)?;
        for size in [44, 50, 150] {
            source
                .resize_exact(size, size, FilterType::Lanczos3)
                .save(dir.join(format!("{size}.png")))?;
        }
    } else {
        fs::write("assets/fliq.ico", generate()?)?;
    }
    Ok(())
}

#[test]
fn committed_icon_matches_source() -> Result<()> {
    let data = fs::read("assets/fliq.ico")?;
    let dir = IconDir::read(std::io::Cursor::new(&data))?;
    assert_eq!(dir.entries().len(), SIZES.len());
    for (entry, size) in dir.entries().iter().zip(SIZES) {
        assert_eq!((entry.width(), entry.height()), (size, size));
        entry.decode()?;
    }
    assert_eq!(generate()?, data);
    Ok(())
}
