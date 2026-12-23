//! Finds pictures whose animation a still output cannot keep.
//!
//! Frames are counted from the container without decoding pixels, and counting
//! stops at the second one. The picture has already been decoded at that point,
//! so a container that ends early only means that no second frame was found.
use crate::formats::{detect, Format};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek},
    path::{Path, PathBuf},
};

/// How many of these files hold more than one frame.
pub(crate) fn count(files: &[PathBuf]) -> usize {
    files
        .iter()
        .filter(|path| detect(path).is_ok_and(|format| is_animated(path, format)))
        .count()
}

/// Tells the user what the output lost.
pub(crate) fn note(stills: usize) -> String {
    if stills == 1 {
        "1 animated file kept only its first frame".into()
    } else {
        format!("{stills} animated files kept only their first frame")
    }
}

pub(super) fn is_animated(path: &Path, format: Format) -> bool {
    let scan = match format {
        Format::Gif => gif,
        Format::Png => png,
        Format::Webp => webp,
        _ => return false,
    };
    File::open(path)
        .and_then(|file| scan(&mut BufReader::new(file)))
        .unwrap_or(false)
}

fn bytes<const N: usize>(file: &mut BufReader<impl Read>) -> io::Result<[u8; N]> {
    let mut data = [0; N];
    file.read_exact(&mut data)?;
    Ok(data)
}

fn skip(file: &mut BufReader<impl Read + Seek>, count: u64) -> io::Result<()> {
    // At most a 32-bit chunk length plus its checksum, so the cast is lossless.
    file.seek_relative(count as i64)
}

fn gif(file: &mut BufReader<impl Read + Seek>) -> io::Result<bool> {
    // The low three bits give the color table size when the top bit is set.
    let table = |flags: u8| match flags & 0x80 {
        0 => 0,
        _ => 3 << ((flags & 7) + 1),
    };
    let header: [u8; 13] = bytes(file)?;
    skip(file, table(header[10]))?;
    let mut found = false;
    loop {
        match bytes(file)? {
            // Extension label.
            [0x21] => skip(file, 1)?,
            [0x2c] if found => return Ok(true),
            [0x2c] => {
                found = true;
                let frame: [u8; 9] = bytes(file)?;
                // Color table, then the LZW code size.
                skip(file, table(frame[8]) + 1)?;
            }
            _ => return Ok(false),
        }
        // Data blocks end with an empty one.
        loop {
            let [size] = bytes(file)?;
            if size == 0 {
                break;
            }
            skip(file, size.into())?;
        }
    }
}

fn png(file: &mut BufReader<impl Read + Seek>) -> io::Result<bool> {
    skip(file, 8)?;
    loop {
        let size = u32::from_be_bytes(bytes(file)?);
        match &bytes(file)? {
            b"acTL" => return Ok(u32::from_be_bytes(bytes(file)?) > 1),
            // The animation header has to come before the pixels.
            b"IDAT" => return Ok(false),
            _ => skip(file, u64::from(size) + 4)?,
        }
    }
}

fn webp(file: &mut BufReader<impl Read + Seek>) -> io::Result<bool> {
    skip(file, 12)?;
    let mut found = false;
    loop {
        let kind: [u8; 4] = bytes(file)?;
        let size = u64::from(u32::from_le_bytes(bytes(file)?));
        if kind == *b"ANMF" && std::mem::replace(&mut found, true) {
            return Ok(true);
        }
        skip(file, size + size % 2)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn scan(data: &[u8], format: Format) -> bool {
        let mut reader = BufReader::with_capacity(16, Cursor::new(data));
        match format {
            Format::Gif => gif(&mut reader),
            Format::Png => png(&mut reader),
            _ => webp(&mut reader),
        }
        .unwrap_or(false)
    }

    // Color tables and pixel data hold block markers, so a scan that does not
    // skip them exactly finds frames that are not there.
    fn gif_file(frames: usize) -> Vec<u8> {
        let mut data = b"GIF89a\x01\0\x01\0\x81\0\0".to_vec();
        data.extend([0x2c; 12]);
        data.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0");
        for _ in 0..frames {
            data.extend(b"\x21\xf9\x04\0\x0a\0\0\0");
            data.extend(b"\x2c\0\0\0\0\x01\0\x01\0\x80");
            data.extend([0x2c; 6]);
            data.extend(b"\x02\x02\x2c\x2c\x01\x2c\0");
        }
        data.push(0x3b);
        data
    }

    fn png_file(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut data = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, body) in chunks {
            data.extend((body.len() as u32).to_be_bytes());
            data.extend(*kind);
            data.extend(*body);
            data.extend([0; 4]);
        }
        data
    }

    fn webp_file(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut data = b"RIFF\0\0\0\0WEBP".to_vec();
        for (kind, body) in chunks {
            data.extend(*kind);
            data.extend((body.len() as u32).to_le_bytes());
            data.extend(*body);
            data.resize(data.len().next_multiple_of(2), 0);
        }
        data
    }

    #[test]
    fn only_a_second_frame_makes_a_gif_animated() {
        for (frames, expected) in [(0, false), (1, false), (2, true), (3, true)] {
            assert_eq!(scan(&gif_file(frames), Format::Gif), expected, "{frames}");
        }
    }

    #[test]
    fn png_needs_an_animation_header_with_several_frames_before_the_pixels() {
        let two = b"\0\0\0\x02\0\0\0\0";
        for (chunks, expected) in [
            (vec![(b"IHDR", &[0; 13][..]), (b"acTL", two)], true),
            (vec![(b"tEXt", &b"acTL"[..]), (b"IDAT", &[0; 3])], false),
            (
                vec![(b"acTL", b"\0\0\0\x01\0\0\0\0"), (b"IDAT", &[])],
                false,
            ),
            (vec![(b"IDAT", &[0; 3]), (b"acTL", two)], false),
        ] {
            assert_eq!(scan(&png_file(&chunks), Format::Png), expected);
        }
    }

    #[test]
    fn webp_frames_are_counted_across_odd_sized_chunks() {
        let frame = (b"ANMF", &b"ANMF\0"[..]);
        let header = (b"VP8X", &[2; 10][..]);
        for (chunks, expected) in [
            (vec![(b"VP8 ", &b"ANMFANMF"[..])], false),
            (vec![header, frame], false),
            (vec![header, frame, frame], true),
            (vec![header, frame, (b"EXIF", b"x"), frame], true),
        ] {
            assert_eq!(scan(&webp_file(&chunks), Format::Webp), expected);
        }
    }

    #[test]
    fn truncated_files_end_the_scan() {
        let png = png_file(&[(b"IHDR", &[0; 13]), (b"acTL", b"\0\0\0\x02\0\0\0\0")]);
        let webp = webp_file(&[(b"ANMF", b"1234"), (b"ANMF", b"1234")]);
        for (data, format) in [
            (gif_file(2), Format::Gif),
            (png, Format::Png),
            (webp, Format::Webp),
        ] {
            assert!(scan(&data, format));
            for end in 0..data.len() {
                // Any answer is fine, as long as the scan stops.
                scan(&data[..end], format);
            }
            assert!(!scan(&data[..20], format));
        }
        // A chunk length that points far past the end of the file.
        assert!(!scan(b"RIFF\0\0\0\0WEBPANMF\xff\xff\xff\xff", Format::Webp));
    }
}
