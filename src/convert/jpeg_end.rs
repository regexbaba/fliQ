//! Finds JPEG files that stop before their end marker, as an interrupted
//! download or copy leaves them. Decoders fill the missing part with gray and
//! report success, so without this check the user would not notice the loss.
use crate::{
    formats::{detect, Format},
    i18n::Translator,
};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek},
    path::{Path, PathBuf},
};

/// How many of these files are cut short.
pub(crate) fn count(files: &[PathBuf]) -> usize {
    files.iter().filter(|path| is_cut_short(path)).count()
}

/// Tells the user what the source lacked.
pub(crate) fn note(partial: usize, text: &Translator) -> String {
    text.fill("partial-note", &[("count", partial.into())])
}

pub(crate) fn is_cut_short(path: &Path) -> bool {
    detect(path).is_ok_and(|format| format == Format::Jpeg)
        && File::open(path)
            .and_then(|file| ends(&mut BufReader::with_capacity(1 << 16, file)))
            .is_ok_and(|ends| !ends)
}

fn byte(file: &mut impl Read) -> io::Result<u8> {
    let mut byte = [0];
    file.read_exact(&mut byte)?;
    Ok(byte[0])
}

/// Whether the end marker of the picture itself is present. Thumbnails have
/// their own, so segments are skipped by length and not searched.
fn ends<R: Read + Seek>(file: &mut BufReader<R>) -> io::Result<bool> {
    match find_end(file) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

fn find_end<R: Read + Seek>(file: &mut BufReader<R>) -> io::Result<()> {
    file.seek_relative(2)?;
    loop {
        // Pixel data, if any, runs up to the next marker.
        loop {
            file.skip_until(0xff)?;
            // Padding repeats the first byte of a marker.
            let mut code = byte(file)?;
            while code == 0xff {
                code = byte(file)?;
            }
            match code {
                // An escaped data byte, or a restart point within the data.
                0 | 0x01 | 0xd0..=0xd7 => {}
                0xd9 => return Ok(()),
                _ => break,
            }
        }
        let size = u16::from_be_bytes([byte(file)?, byte(file)?]);
        file.seek_relative(i64::from(size.saturating_sub(2)))?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn only_a_missing_end_of_the_main_picture_counts() {
        let mut photo = Vec::new();
        image::RgbImage::from_fn(64, 64, |x, y| image::Rgb([x as u8 * 4, y as u8 * 4, 90]))
            .write_to(&mut Cursor::new(&mut photo), image::ImageFormat::Jpeg)
            .unwrap();
        let complete = |data: &[u8]| ends(&mut BufReader::new(Cursor::new(data))).unwrap();
        assert!(complete(&photo));
        // Some cameras add data after the end.
        assert!(complete(&[&photo[..], b"extra"].concat()));
        assert!(!complete(&photo[..photo.len() - 2]));
        assert!(!complete(&photo[..photo.len() / 2]));
        // A complete thumbnail inside metadata is not the end of the picture.
        let size = (photo.len() as u16 + 2).to_be_bytes();
        let nested = [&[0xff, 0xd8, 0xff, 0xe1], &size[..], &photo, &photo[2..]].concat();
        assert!(complete(&nested));
        assert!(!complete(&nested[..nested.len() - 20]));
    }
}
