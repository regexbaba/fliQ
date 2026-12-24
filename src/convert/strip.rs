use crate::{
    error::{FliqError, Result},
    formats::{detect, Format},
    output::write_variant,
};
use image::{metadata::Orientation, ImageDecoder, ImageReader};
use img_parts::{
    jpeg::{markers, Jpeg},
    png::Png,
    riff::{RiffChunk, RiffContent},
    webp::{WebP, CHUNK_EXIF, CHUNK_VP8X, CHUNK_XMP},
    Bytes, ImageEXIF,
};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

/// EXIF that holds nothing but the orientation, so a photo taken upright does
/// not turn on its side when the rest is gone.
fn upright(orientation: Orientation) -> Option<Bytes> {
    if orientation == Orientation::NoTransforms {
        return None;
    }
    let mut exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    exif.extend([orientation.to_exif(), 0, 0, 0, 0, 0, 0, 0]);
    Some(exif.into())
}

pub(super) fn strip(input: &Path) -> Result<PathBuf> {
    let format = detect(input)?;
    if !matches!(format, Format::Jpeg | Format::Png | Format::Webp) {
        return Err(FliqError::UnsupportedFormat);
    }
    let bytes = Bytes::from(fs::read(input)?);
    let orientation = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()?
        .into_decoder()?
        .orientation()?;
    let exif = upright(orientation);
    let clean = match format {
        Format::Jpeg => {
            let mut jpeg = Jpeg::from_bytes(bytes)?;
            // APP1 carries EXIF and both forms of XMP. Photoshop IPTC is in APP13.
            // Keep APP2 intact, including split ICC profiles.
            jpeg.segments_mut()
                .retain(|s| !matches!(s.marker(), markers::APP1 | markers::APP13 | markers::COM));
            jpeg.set_exif(exif);
            jpeg.encoder().bytes()
        }
        Format::Png => {
            let mut png = Png::from_bytes(bytes)?;
            png.chunks_mut().retain(|chunk| {
                !matches!(
                    &chunk.kind(),
                    b"eXIf" | b"tIME" | b"iTXt" | b"tEXt" | b"zTXt"
                )
            });
            png.set_exif(exif);
            png.encoder().bytes()
        }
        Format::Webp => {
            let mut webp = WebP::from_bytes(bytes)?;
            webp.chunks_mut().retain(|chunk| {
                !matches!(chunk.id(), CHUNK_EXIF | CHUNK_XMP) && chunk.id() != *b"IPTC"
            });
            for chunk in webp
                .chunks_mut()
                .iter_mut()
                .filter(|c| c.id() == CHUNK_VP8X)
            {
                if let RiffContent::Data(data) = chunk.content_mut() {
                    let mut flags = data.to_vec();
                    let first = flags.first_mut().ok_or(FliqError::UnsupportedFormat)?;
                    // Clear EXIF and XMP only. ICC, alpha and animation stay intact.
                    *first &= !0x0c;
                    if exif.is_some() {
                        *first |= 0x08;
                    }
                    *data = flags.into();
                }
            }
            if let Some(exif) = exif {
                webp.chunks_mut()
                    .push(RiffChunk::new(CHUNK_EXIF, RiffContent::Data(exif)));
            }
            webp.encoder().bytes()
        }
        _ => return Err(FliqError::UnsupportedFormat),
    };
    write_variant(input, format, "-clean", &clean)
}
