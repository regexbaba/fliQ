use super::image::{decode_oriented, Decoded};
use crate::{
    error::{FliqError, Result},
    resources::check_cancelled,
};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

pub(crate) struct Page {
    header: [u8; 16],
    pub(crate) density: (f64, f64, u16),
}

fn damaged() -> FliqError {
    use image::error::{DecodingError, ImageError, ImageFormatHint};
    let format = ImageFormatHint::Exact(image::ImageFormat::Tiff);
    ImageError::Decoding(DecodingError::new(format, "invalid list of pages")).into()
}

/// Every page of a TIFF in order, without the previews and masks that programs
/// store beside them. The decoder only ever sees the first page.
pub(crate) fn pages(path: &Path) -> Result<Vec<Page>> {
    read_pages(path).map_err(|error| match error {
        FliqError::Io(error) if error.kind() == io::ErrorKind::UnexpectedEof => damaged(),
        error => error,
    })
}

fn read_pages(path: &Path) -> Result<Vec<Page>> {
    let mut file = BufReader::new(File::open(path)?);
    let len = file.get_ref().metadata()?.len();
    let mut header = [0; 16];
    file.read_exact(&mut header)?;
    let (little, big) = match &header[..4] {
        b"II*\0" => (true, false),
        b"MM\0*" => (false, false),
        b"II+\0" if header[4..8] == [8, 0, 0, 0] => (true, true),
        b"MM\0+" if header[4..8] == [0, 8, 0, 0] => (false, true),
        _ => return Err(FliqError::UnsupportedFormat),
    };
    let number = |bytes: &[u8]| {
        let mut buf = [0; 8];
        if little {
            buf[..bytes.len()].copy_from_slice(bytes);
            u64::from_le_bytes(buf)
        } else {
            buf[8 - bytes.len()..].copy_from_slice(bytes);
            u64::from_be_bytes(buf)
        }
    };
    let (width, count_size, entry_size) = if big { (8, 8, 20) } else { (4, 2, 12) };
    let mut next = number(&header[width..2 * width]);
    let mut seen = HashSet::new();
    let mut pages = Vec::new();
    let mut fallback = None;
    let mut entries = 0;
    while next != 0 {
        check_cancelled()?;
        if next < (2 * width) as u64 || next >= len || seen.len() == 65535 || !seen.insert(next) {
            return Err(damaged());
        }
        file.seek(SeekFrom::Start(next))?;
        let mut buf = [0; 20];
        file.read_exact(&mut buf[..count_size])?;
        let count = number(&buf[..count_size]);
        // Bound total work even for overlapping directories.
        if count > 65535
            || entries + count > 8_000_000
            || len - next < (count_size + width) as u64 + count * entry_size as u64
        {
            return Err(damaged());
        }
        entries += count;
        let mut skip = false;
        let mut density = (0., 0., 2);
        for _ in 0..count {
            file.read_exact(&mut buf[..entry_size])?;
            if number(&buf[4..4 + width]) != 1 {
                continue;
            }
            let value = &buf[4 + width..entry_size];
            let tag = number(&buf[..2]);
            match (tag, number(&buf[2..4])) {
                (254, 4) => skip |= number(&value[..4]) & 5 != 0,
                (254, 3) => skip |= number(&value[..2]) & 5 != 0,
                (255, 3) => skip |= number(&value[..2]) == 2,
                (296, 3) => density.2 = number(&value[..2]) as u16,
                (282 | 283, 5) => {
                    let mut rational = [0; 8];
                    if big {
                        rational.copy_from_slice(value);
                    } else {
                        let offset = number(value);
                        if offset > len - 8 {
                            continue;
                        }
                        let resume = file.stream_position()?;
                        file.seek(SeekFrom::Start(offset))?;
                        file.read_exact(&mut rational)?;
                        file.seek(SeekFrom::Start(resume))?;
                    }
                    let dpi = number(&rational[..4]) as f64 / number(&rational[4..]) as f64;
                    if tag == 282 {
                        density.0 = dpi
                    } else {
                        density.1 = dpi
                    }
                }
                _ => {}
            }
        }
        let page = Page { header, density };
        if !skip {
            pages.push(page);
        } else if seen.len() == 1 {
            fallback = Some(page);
        }
        file.read_exact(&mut header[width..2 * width])?;
        next = number(&header[width..2 * width]);
    }
    if pages.is_empty() {
        pages.push(fallback.ok_or_else(damaged)?);
    }
    Ok(pages)
}

// Replace just the header on reads. All offsets remain relative to the original file.
struct Reader<'a> {
    file: File,
    header: &'a [u8; 16],
    pos: u64,
}

impl Read for Reader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(buf)?;
        if self.pos < 16 {
            let rest = &self.header[self.pos as usize..];
            let size = rest.len().min(n);
            buf[..size].copy_from_slice(&rest[..size]);
        }
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Reader<'_> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.pos = self.file.seek(from)?;
        Ok(self.pos)
    }
}

impl Page {
    pub(crate) fn reader(
        &self,
        path: &Path,
    ) -> Result<image::ImageReader<impl io::BufRead + Seek + '_>> {
        let reader = Reader {
            file: File::open(path)?,
            header: &self.header,
            pos: 0,
        };
        Ok(image::ImageReader::with_format(
            BufReader::new(reader),
            image::ImageFormat::Tiff,
        ))
    }

    pub(crate) fn decode(&self, path: &Path) -> Result<(Decoded, bool)> {
        decode_oriented(self.reader(path)?)
    }
}
