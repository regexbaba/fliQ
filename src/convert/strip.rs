use crate::{
    error::{FliqError, Result},
    formats::{detect, Format},
    log,
    output::write_variant,
};
use image::{metadata::Orientation, ImageDecoder, ImageReader};
use img_parts::{
    jpeg::{markers, Jpeg},
    png::Png,
    riff::RiffContent,
    webp::{WebP, CHUNK_EXIF, CHUNK_VP8X, CHUNK_XMP},
    Bytes,
};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

pub(super) fn strip(input: &Path) -> Result<PathBuf> {
    let format = detect(input)?;
    if !matches!(format, Format::Jpeg | Format::Png | Format::Webp) {
        return Err(FliqError::UnsupportedFormat);
    }
    let bytes = Bytes::from(fs::read(input)?);
    let clean = match format {
        Format::Jpeg => {
            let mut decoder = ImageReader::new(Cursor::new(&bytes))
                .with_guessed_format()?
                .into_decoder()?;
            if decoder.orientation()? != Orientation::NoTransforms {
                log::report(&format!("warning: {}: removing EXIF orientation without rotating pixels, the image may appear rotated",input.display()));
            }
            let mut jpeg = Jpeg::from_bytes(bytes.clone())?;
            // APP1 carries EXIF and both forms of XMP. Photoshop IPTC is in APP13.
            // Keep APP2 intact, including split ICC profiles.
            jpeg.segments_mut()
                .retain(|s| !matches!(s.marker(), markers::APP1 | markers::APP13 | markers::COM));
            jpeg.encoder().bytes()
        }
        Format::Png => {
            let mut png = Png::from_bytes(bytes)?;
            png.chunks_mut().retain(|chunk| match &chunk.kind() {
                b"eXIf" | b"tIME" => false,
                b"iTXt" | b"tEXt" | b"zTXt" => {
                    chunk.contents().starts_with(b"Raw profile type icc")
                }
                _ => true,
            });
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
                    *first &= !0x0c; // Clear EXIF and XMP only. ICC, alpha and animation stay intact.
                    *data = flags.into();
                }
            }
            webp.encoder().bytes()
        }
        _ => return Err(FliqError::UnsupportedFormat),
    };
    write_variant(input, format, "-clean", &clean)
}
