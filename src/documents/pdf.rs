use crate::{
    convert::{
        icc,
        image::{encode, on_white, ImageOptions},
        tiff,
    },
    error::{Code, FliqError, Result},
    formats::Format,
    resources::check_cancelled,
};
use flate2::{write::ZlibEncoder, Compression};
use pdf_writer::{Chunk, Content, Filter, Finish, Name, Rect, Ref};
use pdfium_render::prelude::{
    PdfBitmap, PdfBitmapFormat, PdfRenderConfig, Pdfium, PdfiumError, PdfiumInternalError,
};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
};

const PDF_HEADER: &[u8] = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n";
const MAX_PAGE_POINTS: f64 = 14_400.0;
const MAX_XREF_OFFSET: u64 = 9_999_999_999;

struct PdfStream<W: Write> {
    writer: BufWriter<W>,
    offset: u64,
    offsets: Vec<u64>,
}

impl<W: Write> PdfStream<W> {
    fn new(inner: W, object_count: usize) -> Result<Self> {
        let mut stream = Self {
            writer: BufWriter::new(inner),
            offset: 0,
            offsets: Vec::with_capacity(object_count),
        };
        stream.write_raw(PDF_HEADER)?;
        Ok(stream)
    }

    fn write_raw(&mut self, bytes: &[u8]) -> Result<()> {
        self.writer.write_all(bytes)?;
        let len = u64::try_from(bytes.len()).map_err(|_| FliqError::InvalidDimensions)?;
        self.offset = self
            .offset
            .checked_add(len)
            .ok_or(FliqError::InvalidDimensions)?;
        Ok(())
    }

    fn write_object(&mut self, id: i32, chunk: &Chunk) -> Result<()> {
        let expected_index = id
            .checked_sub(1)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(FliqError::InvalidDimensions)?;
        if self.offsets.len() != expected_index {
            return Err(FliqError::document(
                Code::Internal,
                "PDF object sequence mismatch",
            ));
        }
        self.offsets.push(self.offset);
        self.write_chunk(chunk)
    }

    fn write_chunk(&mut self, chunk: &Chunk) -> Result<()> {
        let raw = chunk.as_bytes();
        let leading = raw.iter().take_while(|b| b.is_ascii_whitespace()).count();
        let body = &raw[leading..];
        if body.is_empty() {
            return Err(FliqError::document(Code::Internal, "Empty PDF object"));
        }
        self.write_raw(body)?;
        if !body.ends_with(b"\n") {
            self.write_raw(b"\n")?;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        let xref_offset = self.offset;
        let size = self
            .offsets
            .len()
            .checked_add(1)
            .ok_or(FliqError::InvalidDimensions)?;
        writeln!(self.writer, "xref")?;
        writeln!(self.writer, "0 {size}")?;
        self.writer.write_all(b"0000000000 65535 f \n")?;
        for &offset in &self.offsets {
            if offset > MAX_XREF_OFFSET {
                return Err(FliqError::document(
                    Code::PdfTooLarge,
                    "PDF exceeds 10-digit xref offset limit",
                ));
            }
            writeln!(self.writer, "{offset:010} 00000 n ")?;
        }
        writeln!(self.writer, "trailer")?;
        writeln!(self.writer, "<< /Size {size} /Root 1 0 R >>")?;
        writeln!(self.writer, "startxref")?;
        writeln!(self.writer, "{xref_offset}")?;
        writeln!(self.writer, "%%EOF")?;
        self.writer.flush()?;
        Ok(())
    }
}

type Dpi = (f64, f64);

fn page_dimensions(w: u32, h: u32, dpi: Option<Dpi>) -> Result<(f32, f32)> {
    if w == 0 || h == 0 {
        return Err(FliqError::InvalidDimensions);
    }
    let (w, h) = (f64::from(w), f64::from(h));
    if let Some((x, y)) = dpi {
        let (width, height) = (w * 72. / x, h * 72. / y);
        if (72.0..=1200.).contains(&x)
            && (72.0..=1200.).contains(&y)
            && width.max(height) <= MAX_PAGE_POINTS
        {
            return Ok((width as f32, height as f32));
        }
    }
    let scale = (595. / w.min(h)).min(842. / w.max(h)).min(1.);
    Ok(((w * scale) as f32, (h * scale) as f32))
}

struct PageImage {
    w: u32,
    h: u32,
    bytes: Vec<u8>,
    filter: Filter,
    gray: bool,
    profile: Option<Vec<u8>>,
    orientation: u8,
    dpi: Option<Dpi>,
}

// PDF coordinates start at the bottom left, EXIF at the top left.
fn placement(turn: u8, w: f32, h: f32) -> [f32; 6] {
    match turn {
        2 => [-w, 0., 0., h, w, 0.],
        3 => [-w, 0., 0., -h, w, h],
        4 => [w, 0., 0., -h, 0., h],
        5 => [0., -h, -w, 0., w, h],
        6 => [0., -h, w, 0., 0., h],
        7 => [0., h, w, 0., 0., 0.],
        8 => [0., h, -w, 0., w, 0.],
        _ => [w, 0., 0., h, 0., 0.],
    }
}

fn photo_dpi(x: f64, y: f64, unit: u16) -> Option<Dpi> {
    let factor = match unit {
        2 => 1.,
        3 => 2.54,
        _ => return None,
    };
    let (x, y) = (x * factor, y * factor);
    ((72.0..=1200.).contains(&x)
        && (72.0..=1200.).contains(&y)
        && !(x == y && matches!(x, 72.0 | 96.0)))
    .then_some((x, y))
}

// Only the primary TIFF directory describes the full image.
fn exif_density(data: &[u8]) -> Option<Dpi> {
    let little = match data.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let short = |b: &[u8]| {
        let n = u16::from_be_bytes([b[0], b[1]]);
        if little {
            n.swap_bytes()
        } else {
            n
        }
    };
    let long = |b: &[u8]| {
        let n = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        if little {
            n.swap_bytes()
        } else {
            n
        }
    };
    let dir = data.get(long(data.get(4..8)?) as usize..)?;
    let count = usize::from(short(dir.get(..2)?));
    let (mut x, mut y, mut unit) = (0., 0., 2);
    for field in dir.get(2..2 + count * 12)?.as_chunks::<12>().0 {
        if long(&field[4..]) != 1 {
            continue;
        }
        match (short(field), short(&field[2..])) {
            (tag @ (282 | 283), 5) => {
                let value = data.get(long(&field[8..]) as usize..)?.get(..8)?;
                let dpi = f64::from(long(value)) / f64::from(long(&value[4..]));
                if tag == 282 {
                    x = dpi;
                } else {
                    y = dpi;
                }
            }
            (296, 3) => unit = short(&field[8..]),
            _ => {}
        }
    }
    photo_dpi(x, y, unit)
}

fn jpeg(data: &[u8]) -> Option<PageImage> {
    use image::{codecs::jpeg::JpegDecoder, ImageDecoder};
    let mut decoder = JpegDecoder::new(std::io::Cursor::new(data)).ok()?;
    let (w, h) = decoder.dimensions();
    let orientation = decoder.orientation().ok()?.to_exif();
    let profile = decoder.icc_profile().ok().flatten().and_then(icc::keep);
    drop(decoder);
    let mut rest = data.strip_prefix(b"\xff\xd8")?;
    let mut bytes = Vec::with_capacity(data.len());
    bytes.extend_from_slice(b"\xff\xd8");
    let mut components: &[[u8; 3]] = &[];
    let mut progressive = false;
    let mut covered = [0_u64; 3];
    let mut adobe = None;
    let mut rgb = false;
    let mut tables = (false, false);
    loop {
        rest = rest.strip_prefix(&[0xff])?;
        while rest.first() == Some(&0xff) {
            rest = &rest[1..];
        }
        let (&marker, tail) = rest.split_first()?;
        if marker == 0xd9 {
            // Phones append previews, depth or gain maps after the picture.
            if components.is_empty()
                || covered[..components.len()]
                    .iter()
                    .any(|&bits| bits != u64::MAX)
            {
                return None;
            }
            bytes.extend_from_slice(b"\xff\xd9");
            break;
        }
        let len = usize::from(u16::from_be_bytes(tail.get(..2)?.try_into().ok()?));
        let segment = tail.get(..len)?;
        let body = segment.get(2..)?;
        rest = tail.get(len..)?;
        match marker {
            0xee if body.starts_with(b"Adobe") => {
                if body.len() != 12 || body[11] > 1 || adobe.is_some() || covered != [0; 3] {
                    return None;
                }
                adobe = Some(body[11]);
            }
            0xe0..=0xef | 0xfe => continue,
            0xc0 | 0xc2 if components.is_empty() => {
                progressive = marker == 0xc2;
                let count = *body.get(5)?;
                if body[0] != 8
                    || !matches!(count, 1 | 3)
                    || body.len() != 6 + 3 * usize::from(count)
                {
                    return None;
                }
                components = body[6..].as_chunks::<3>().0;
                if count == 3 {
                    let ids = [body[6], body[9], body[12]];
                    rgb = ids == *b"RGB";
                    if !rgb && ids != [1, 2, 3] && ids != [0, 1, 2] {
                        return None;
                    }
                }
            }
            0xdb => tables.0 = true,
            0xc4 => tables.1 = true,
            0xdd if body.len() == 2 => {}
            0xda if tables == (true, true) => {
                let n = usize::from(*body.first()?);
                if n == 0 || n > components.len() || body.len() != 4 + 2 * n {
                    return None;
                }
                // A progressive file can end cleanly after only a preview scan.
                let (selectors, spectral) = body[1..].split_at(2 * n);
                let [first, last, approx] = *spectral.first_chunk::<3>()?;
                if first > last
                    || last > 63
                    || (!progressive && spectral != [0, 63, 0])
                    || (progressive && if first == 0 { last != 0 } else { n != 1 })
                {
                    return None;
                }
                let band = (u64::MAX << first) & (u64::MAX >> (63 - last));
                for [id, _] in selectors.as_chunks::<2>().0 {
                    let i = components.iter().position(|c| c[0] == *id)?;
                    if approx < 16 {
                        if covered[i] & band != 0 {
                            return None;
                        }
                        covered[i] |= band;
                    } else if covered[i] & band != band {
                        return None;
                    }
                }
            }
            _ => return None,
        }
        bytes.extend_from_slice(&[0xff, marker]);
        bytes.extend_from_slice(segment);
        if marker == 0xda {
            // Stuffed bytes and restart markers belong to this scan.
            let mut end = 0;
            loop {
                end += rest.get(end..)?.iter().position(|&b| b == 0xff)?;
                if !matches!(rest.get(end + 1)?, 0 | 0xd0..=0xd7) {
                    break;
                }
                end += 2;
            }
            if end == 0 {
                return None;
            }
            bytes.extend_from_slice(&rest[..end]);
            rest = &rest[end..];
        }
    }
    if rgb && adobe.is_none() {
        bytes.splice(2..2, *b"\xff\xee\0\x0eAdobe\0\x64\0\0\0\0\0");
    }
    Some(PageImage {
        w,
        h,
        bytes,
        filter: Filter::DctDecode,
        gray: components.len() == 1,
        profile,
        orientation,
        dpi: jpeg_density(data),
    })
}

fn jpeg_density(data: &[u8]) -> Option<Dpi> {
    let mut rest = data.strip_prefix(b"\xff\xd8")?;
    let mut dpi = None;
    while let [0xff, marker, tail @ ..] = rest {
        if *marker == 0xff {
            rest = &rest[1..];
            continue;
        }
        let [high, low, ..] = *tail else { break };
        let len = usize::from(u16::from_be_bytes([high, low]));
        let Some(body) = tail.get(2..len) else { break };
        match marker {
            // The picture itself follows.
            0xda => break,
            0xe0 if body.starts_with(b"JFIF\0") && body.len() >= 12 => {
                dpi = dpi.or_else(|| {
                    photo_dpi(
                        u16::from_be_bytes([body[8], body[9]]).into(),
                        u16::from_be_bytes([body[10], body[11]]).into(),
                        u16::from(body[7]) + 1,
                    )
                });
            }
            0xe1 if body.starts_with(b"Exif\0\0") => {
                dpi = exif_density(&body[6..]).or(dpi);
            }
            _ => {}
        }
        rest = &tail[len..];
    }
    dpi
}

fn png_density(path: &Path) -> Option<Dpi> {
    let reader = png::Decoder::new(std::io::BufReader::new(File::open(path).ok()?))
        .read_info()
        .ok()?;
    let p = reader.info().pixel_dims?;
    if p.unit != png::Unit::Meter {
        return None;
    }
    let dpi = |per_meter: u32| (f64::from(per_meter) * 0.0254).round();
    photo_dpi(dpi(p.xppu), dpi(p.yppu), 2)
}

fn encode_page_image(file: &Path) -> Result<PageImage> {
    use crate::convert::image::decode_oriented;
    use image::ImageReader;
    use std::io::Cursor;
    let format = crate::formats::detect(file)?;
    let (decoded, dpi, lossy) = match format {
        Format::Jpeg => {
            let data = fs::read(file)?;
            if let Some(page) = jpeg(&data) {
                return Ok(page);
            }
            let dpi = jpeg_density(&data);
            (
                decode_oriented(ImageReader::with_format(
                    Cursor::new(data),
                    image::ImageFormat::Jpeg,
                ))?,
                dpi,
                false,
            )
        }
        Format::Webp => {
            let data = img_parts::Bytes::from(fs::read(file)?);
            let lossy = img_parts::webp::WebP::from_bytes(data.clone())?.has_chunk(*b"VP8 ");
            (
                decode_oriented(ImageReader::with_format(
                    Cursor::new(data),
                    image::ImageFormat::WebP,
                ))?,
                None,
                lossy,
            )
        }
        Format::Png => (
            decode_oriented(ImageReader::open(file)?.with_guessed_format()?)?,
            png_density(file),
            false,
        ),
        _ => ((super::picture(file)?, false), None, format == Format::Heic),
    };
    encode_pixels(decoded, dpi, lossy)
}

fn encode_pixels(
    ((mut picture, profile), turned): (super::raster::Decoded, bool),
    dpi: Option<Dpi>,
    lossy: bool,
) -> Result<PageImage> {
    let dpi = if turned {
        dpi.map(|(x, y)| (y, x))
    } else {
        dpi
    };
    let (w, h) = (picture.width(), picture.height());
    let mut page = PageImage {
        w,
        h,
        bytes: Vec::new(),
        filter: Filter::FlateDecode,
        gray: false,
        profile: None,
        orientation: 1,
        dpi,
    };
    if lossy
        && (!picture.color().has_alpha()
            || picture
                .as_rgba8()
                .is_some_and(|rgba| rgba.pixels().all(|p| p[3] == 255)))
    {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut page.bytes, 90)
            .encode_image(&picture.into_rgb8())?;
        page.filter = Filter::DctDecode;
        page.profile = profile;
        return Ok(page);
    }
    if let Some(data) = profile {
        icc::to_srgb(&mut picture, &data);
    }
    let pixels = picture.into_rgba8();
    if w == 0 || h == 0 {
        return Err(FliqError::InvalidDimensions);
    }
    let row_bytes = usize::try_from(w)
        .ok()
        .and_then(|width| width.checked_mul(3))
        .ok_or(FliqError::InvalidDimensions)?;
    let mut compressed = ZlibEncoder::new(Vec::new(), Compression::fast());
    let mut row = Vec::with_capacity(row_bytes);
    for line in pixels.rows() {
        row.clear();
        row.extend(line.flat_map(on_white));
        compressed.write_all(&row)?;
    }
    drop(row);
    drop(pixels);
    page.bytes = compressed.finish()?;
    Ok(page)
}

pub(super) fn write(files: &[PathBuf], out: &mut File) -> Result<()> {
    write_to(files, out)
}

fn write_to<W: Write>(files: &[PathBuf], out: W) -> Result<()> {
    let grouped = |file: &Path, error: FliqError| {
        if files.len() == 1 || matches!(error, FliqError::Cancelled) {
            error
        } else {
            error.in_group(file)
        }
    };
    let mut inputs = Vec::new();
    for file in files {
        check_cancelled()?;
        if crate::formats::detect(file).map_err(|e| grouped(file, e))? == Format::Tiff {
            let pages = tiff::pages(file).map_err(|e| grouped(file, e))?;
            inputs.extend(pages.into_iter().map(|page| (file, Some(page))));
        } else {
            inputs.push((file, None));
        }
        if inputs.len() > 65535 {
            return Err(FliqError::InvalidDimensions);
        }
    }
    let count = i32::try_from(inputs.len())
        .ok()
        .filter(|&n| n > 0 && n < (i32::MAX - 3) / 4)
        .ok_or(FliqError::InvalidDimensions)?;
    let object_count = inputs
        .len()
        .checked_mul(3)
        .and_then(|n| n.checked_add(2))
        .ok_or(FliqError::InvalidDimensions)?;
    let mut stream = PdfStream::new(out, object_count)?;
    let tree = Ref::new(2);

    let mut catalog = Chunk::new();
    catalog
        .indirect(Ref::new(1))
        .dict()
        .pair(Name(b"Type"), Name(b"Catalog"))
        .pair(Name(b"Pages"), tree);
    stream.write_object(1, &catalog)?;
    drop(catalog);

    let mut pages = Chunk::new();
    pages
        .pages(tree)
        .kids((0..count).map(|i| Ref::new(3 + i * 3)))
        .count(count);
    stream.write_object(2, &pages)?;
    drop(pages);

    // Number optional ICC streams after all fixed page objects, but write
    // each with its page so only offsets survive to the cross-reference table.
    let mut profile_offsets = Vec::new();
    let name = Name(b"Picture");
    for (index, (file, tiff)) in inputs.into_iter().enumerate() {
        check_cancelled()?;
        let page_index = i32::try_from(index).map_err(|_| FliqError::InvalidDimensions)?;
        let base = 3 + 3 * page_index;
        let bitmap = Ref::new(base + 1);
        let contents = Ref::new(base + 2);

        let PageImage {
            w,
            h,
            bytes: compressed,
            filter,
            gray,
            profile,
            orientation,
            dpi,
        } = match tiff {
            Some(page) => {
                let (x, y, unit) = page.density;
                page.decode(file)
                    .and_then(|decoded| encode_pixels(decoded, photo_dpi(x, y, unit), false))
            }
            None => encode_page_image(file),
        }
        .map_err(|e| grouped(file, e))?;
        let image_width = i32::try_from(w).map_err(|_| FliqError::InvalidDimensions)?;
        let image_height = i32::try_from(h).map_err(|_| FliqError::InvalidDimensions)?;
        let (mut page_width, mut page_height) = page_dimensions(w, h, dpi)?;
        if orientation >= 5 {
            std::mem::swap(&mut page_width, &mut page_height);
        }

        let mut page_chunk = Chunk::new();
        let mut page = page_chunk.page(Ref::new(base));
        page.parent(tree)
            .contents(contents)
            .media_box(Rect::new(0., 0., page_width, page_height));
        page.resources().x_objects().pair(name, bitmap);
        page.finish();
        stream.write_object(base, &page_chunk)?;
        drop(page_chunk);

        let mut image_chunk = Chunk::new();
        let mut image = image_chunk.image_xobject(bitmap, &compressed);
        image
            .width(image_width)
            .height(image_height)
            .bits_per_component(8);
        if gray {
            image.color_space().device_gray();
        } else if let Some(data) = profile {
            let id = Ref::new(3 + 3 * count + profile_offsets.len() as i32);
            let mut chunk = Chunk::new();
            chunk.icc_profile(id, &data).n(3);
            profile_offsets.push(stream.offset);
            stream.write_chunk(&chunk)?;
            image.color_space().icc_based(id);
        } else {
            image.color_space().device_rgb();
        }
        image.filter(filter);
        image.finish();
        drop(compressed);
        stream.write_object(base + 1, &image_chunk)?;
        drop(image_chunk);

        let mut content = Content::new();
        content
            .transform(placement(orientation, page_width, page_height))
            .x_object(name);
        let mut content_chunk = Chunk::new();
        content_chunk.stream(contents, &content.finish());
        stream.write_object(base + 2, &content_chunk)?;
    }

    stream.offsets.extend(profile_offsets);
    stream.finish()?;
    check_cancelled()
}

pub(super) fn pdf_error(error: PdfiumError) -> FliqError {
    use PdfiumInternalError::{FileError, FormatError, PasswordError, SecurityError};
    let code = match &error {
        PdfiumError::PdfiumLibraryInternalError(PasswordError | SecurityError) => Code::PdfLocked,
        PdfiumError::PdfiumLibraryInternalError(FileError | FormatError) => Code::PdfDamaged,
        PdfiumError::LoadLibraryError(_) => Code::PdfEngineLoad,
        PdfiumError::NoPagesInDocument => Code::PdfPages,
        _ => Code::PdfFailed,
    };
    FliqError::document(code, format!("PDFium: {error}"))
}

// PDFium is not thread-safe, while conversions run in parallel on Rayon.
// Every library call, from binding through page rendering, happens under
// this lock. Failures are never stored, so a cancelled download can retry.
static ENGINE: Mutex<Option<Pdfium>> = Mutex::new(None);

#[cfg(windows)]
pub(super) fn with_pdfium<T>(windowed: bool, work: impl FnOnce(&Pdfium) -> Result<T>) -> Result<T> {
    with_library(|| crate::ffmpeg::manager::pdfium_path(windowed), work)
}

#[cfg(windows)]
fn with_library<T>(
    find: impl FnOnce() -> Result<std::path::PathBuf>,
    work: impl FnOnce(&Pdfium) -> Result<T>,
) -> Result<T> {
    let mut engine = ENGINE.lock().unwrap_or_else(PoisonError::into_inner);
    if engine.is_none() {
        *engine = Some(
            Pdfium::bind_to_library(find()?)
                .map(Pdfium::new)
                .map_err(pdf_error)?,
        );
    }
    let pdfium = engine
        .as_ref()
        .ok_or_else(|| FliqError::document(Code::PdfEngineLoad, "PDFium: library not loaded"))?;
    work(pdfium)
}

// Other systems use a PDFium installed by the package manager.
#[cfg(not(windows))]
pub(super) fn with_pdfium<T>(
    _windowed: bool,
    work: impl FnOnce(&Pdfium) -> Result<T>,
) -> Result<T> {
    let mut engine = ENGINE.lock().unwrap_or_else(PoisonError::into_inner);
    if engine.is_none() {
        *engine = Some(
            Pdfium::bind_to_system_library()
                .map(Pdfium::new)
                .map_err(|_| {
                    FliqError::document(Code::PdfEngineLoad, "PDFium library not found")
                })?,
        );
    }
    let pdfium = engine
        .as_ref()
        .ok_or_else(|| FliqError::document(Code::PdfEngineLoad, "PDFium: library not loaded"))?;
    work(pdfium)
}

/// A small picture of the first page, `side` pixels at most. Never downloads
/// the engine, since a preview is not worth asking for that.
#[cfg(windows)]
pub(crate) fn first_page(input: &Path, side: u16) -> Result<image::RgbaImage> {
    with_library(crate::ffmpeg::manager::pdfium_present, |pdfium| {
        let pdf = pdfium.load_pdf_from_file(input, None).map_err(pdf_error)?;
        let page = pdf.pages().get(0).map_err(pdf_error)?;
        let (w, h) = (page.width().value, page.height().value);
        if !(w >= 1.0 && h >= 1.0) {
            return Err(FliqError::InvalidDimensions);
        }
        let scale = f32::from(side) / w.max(h);
        let size = |v: f32| (v * scale).round().max(1.0) as u32;
        let mut pixels = image::RgbaImage::new(size(w), size(h));
        let config = PdfRenderConfig::new()
            .set_target_size(pixels.width() as i32, pixels.height() as i32)
            .set_reverse_byte_order(true);
        let (width, height) = (pixels.width() as i32, pixels.height() as i32);
        {
            let mut bitmap =
                PdfBitmap::from_bytes(width, height, PdfBitmapFormat::BGRA, pixels.as_mut())
                    .map_err(pdf_error)?;
            page.render_into_bitmap_with_config(&mut bitmap, &config)
                .map_err(pdf_error)?;
        }
        Ok(pixels)
    })
}

/// Encode pages on other threads while the calling thread draws the next one.
/// `draw` hands each page over and stops when that returns false.
fn encode_pages(
    threads: usize,
    save: impl Fn(&Path, image::RgbaImage) -> Result<()> + Sync,
    draw: impl FnOnce(&mut dyn FnMut(PathBuf, image::RgbaImage) -> Result<bool>) -> Result<()>,
) -> Result<()> {
    // Larger pages are saved before the next one, so that they do not add up.
    const LARGE: usize = 8_000_000;
    if threads == 0 {
        return draw(&mut |path, page| save(&path, page).map(|()| true));
    }
    let failed = AtomicBool::new(false);
    std::thread::scope(|scope| {
        // A page waits here only until a thread is free for it.
        let (sender, receiver) = mpsc::sync_channel::<(PathBuf, image::RgbaImage)>(0);
        let receiver = Arc::new(Mutex::new(receiver));
        let encoders: Vec<_> = (0..threads)
            .map(|_| {
                let (receiver, save, failed) = (receiver.clone(), &save, &failed);
                scope.spawn(move || loop {
                    let next = receiver
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .recv();
                    let Ok((path, page)) = next else {
                        return Ok(());
                    };
                    if let Err(error) = save(&path, page) {
                        failed.store(true, Ordering::Relaxed);
                        return Err(error);
                    }
                })
            })
            .collect();
        // Sending fails once every thread has ended.
        drop(receiver);
        let drawn = draw(&mut |path, page| {
            if page.width() as usize * page.height() as usize > LARGE {
                save(&path, page)?;
            } else if sender.send((path, page)).is_err() {
                return Ok(false);
            }
            Ok(!failed.load(Ordering::Relaxed))
        });
        drop(sender);
        let saved = encoders.into_iter().try_for_each(|thread| {
            thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        });
        drawn.and(saved)
    })
}

fn render(
    input: &Path,
    to: Format,
    opts: &ImageOptions,
    windowed: bool,
    stage: &Path,
) -> Result<()> {
    let paper;
    let opts = if opts.jpeg_background == [255; 3] {
        opts
    } else {
        paper = ImageOptions {
            jpeg_background: [255; 3],
            ..opts.clone()
        };
        &paper
    };
    with_pdfium(windowed, |pdfium| {
        let pdf = pdfium.load_pdf_from_file(input, None).map_err(pdf_error)?;
        let pages = pdf.pages();
        if pages.is_empty() {
            return Err(pdf_error(PdfiumError::NoPagesInDocument));
        }
        let config = PdfRenderConfig::new()
            .scale_page_by_factor(2.0)
            .set_reverse_byte_order(true);
        let save = |path: &Path, page| {
            let mut file = File::create_new(path)?;
            encode(
                image::DynamicImage::ImageRgba8(page),
                None,
                to,
                opts,
                &mut file,
            )
        };
        encode_pages(crate::resources::page_encoders(opts), save, |hand_over| {
            for index in 0..pages.len() {
                check_cancelled()?;
                let page = pages.get(index).map_err(pdf_error)?;
                let (w, h) = (page.width().value * 2., page.height().value * 2.);
                if !(1.0..=32767.0).contains(&w)
                    || !(1.0..=32767.0).contains(&h)
                    || w * h > 64_000_000.0
                {
                    return Err(FliqError::InvalidDimensions);
                }
                // Match PdfRenderConfig rounding. Four bytes per pixel already
                // satisfy PDFium's stride alignment. Render straight into the
                // image buffer instead of copying a second page-sized bitmap.
                let (width, height) = (w.round() as u32, h.round() as u32);
                if width * height > 64_000_000 {
                    return Err(FliqError::InvalidDimensions);
                }
                let mut pixels = image::RgbaImage::new(width, height);
                {
                    let mut bitmap = PdfBitmap::from_bytes(
                        width as i32,
                        height as i32,
                        PdfBitmapFormat::BGRA,
                        pixels.as_mut(),
                    )
                    .map_err(pdf_error)?;
                    page.render_into_bitmap_with_config(&mut bitmap, &config)
                        .map_err(pdf_error)?;
                }
                let path = stage.join(format!("page-{:03}.{}", index + 1, to.extension()));
                if !hand_over(path, pixels)? {
                    break;
                }
            }
            Ok(())
        })
    })
}

pub(super) fn pages(
    input: &Path,
    to: Format,
    opts: &ImageOptions,
    windowed: bool,
) -> Result<PathBuf> {
    staged_pages(input, "-pages", |dir| {
        render(input, to, opts, windowed, dir)
    })
}

pub(crate) fn staged_pages(
    input: &Path,
    suffix: &str,
    write: impl FnOnce(&Path) -> Result<()>,
) -> Result<PathBuf> {
    let parent = input
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Canonicalizing supplies the extended-length prefix for long paths,
    // as in output::publish. The user still sees the path they passed.
    let directory = parent.canonicalize()?;
    let stage = tempfile::tempdir_in(&directory)?;
    write(stage.path())?;
    check_cancelled()?;
    // Windows never replaces a directory in a rename. Publish only once
    // every page has encoded, retrying collisions with other workers.
    for i in 0..=999 {
        let mut stem = input
            .file_stem()
            .ok_or(FliqError::UnsupportedFormat)?
            .to_owned();
        stem.push(suffix);
        if i != 0 {
            stem.push(format!(" ({i})"));
        }
        let target = directory.join(&stem);
        if target.try_exists()? {
            continue;
        }
        match fs::rename(stage.path(), &target) {
            Ok(()) => {
                let _ = stage.keep();
                return Ok(input.with_file_name(stem));
            }
            Err(_) if target.try_exists()? => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(FliqError::OutputNamesExhausted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Read;

    fn write_png(dir: &Path, name: &str, image: RgbaImage) -> PathBuf {
        let path = dir.join(name);
        let file = File::create(&path).unwrap();
        let mut writer = BufWriter::new(file);
        DynamicImage::ImageRgba8(image)
            .write_to(&mut writer, ImageFormat::Png)
            .unwrap();
        writer.flush().unwrap();
        path
    }

    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    fn rfind_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .rposition(|window| window == needle)
    }

    fn parse_xref(pdf: &[u8]) -> (Vec<usize>, usize) {
        assert!(pdf.starts_with(b"%PDF-1.7\n"));
        assert_eq!(pdf[9], b'%');
        assert!(pdf[10..14].iter().all(|&b| b >= 0x80));
        assert_eq!(pdf[14], b'\n');

        let startxref_pos = rfind_subslice(pdf, b"\nstartxref\n").unwrap();
        let tail = std::str::from_utf8(&pdf[startxref_pos + 1..]).unwrap();
        let mut tail_lines = tail.lines();
        assert_eq!(tail_lines.next(), Some("startxref"));
        let xref_offset: usize = tail_lines.next().unwrap().parse().unwrap();
        assert_eq!(tail_lines.next(), Some("%%EOF"));
        assert_eq!(tail_lines.next(), None);

        let xref_section = &pdf[xref_offset..startxref_pos + 1];
        assert!(xref_section.starts_with(b"xref\n"));
        let rest = &xref_section[b"xref\n".len()..];
        let header_end = rest.iter().position(|&b| b == b'\n').unwrap();
        let header = std::str::from_utf8(&rest[..header_end]).unwrap();
        let mut header_parts = header.split_ascii_whitespace();
        assert_eq!(header_parts.next(), Some("0"));
        let size: usize = header_parts.next().unwrap().parse().unwrap();
        assert_eq!(header_parts.next(), None);
        assert!(size >= 2);

        let entries_start = header_end + 1;
        let entries_len = size * 20;
        let entries = &rest[entries_start..entries_start + entries_len];
        assert_eq!(&entries[0..20], b"0000000000 65535 f \n");

        let mut offsets = Vec::with_capacity(size);
        offsets.push(0usize);
        for id in 1..size {
            let entry = &entries[id * 20..(id + 1) * 20];
            assert_eq!(&entry[10..20], b" 00000 n \n");
            let offset: usize = std::str::from_utf8(&entry[..10]).unwrap().parse().unwrap();
            let prefix = format!("{id} 0 obj");
            assert!(
                pdf[offset..].starts_with(prefix.as_bytes()),
                "object {id} offset {offset} does not start with `{prefix}`"
            );
            offsets.push(offset);
        }

        let trailer = std::str::from_utf8(&rest[entries_start + entries_len..]).unwrap();
        assert!(trailer.starts_with("trailer\n"));
        assert!(trailer.contains(&format!("/Size {size}")));
        assert!(trailer.contains("/Root 1 0 R"));
        (offsets, xref_offset)
    }

    fn parse_pdf_objects(pdf: &[u8]) -> Vec<Vec<u8>> {
        let (offsets, xref_offset) = parse_xref(pdf);
        let size = offsets.len();
        let mut objects = vec![Vec::new(); size];
        for id in 1..size {
            let start = offsets[id];
            let end = if id + 1 < size {
                offsets[id + 1]
            } else {
                xref_offset
            };
            assert!(start < end);
            objects[id] = pdf[start..end].to_vec();
        }
        objects
    }

    fn parse_int_entry(obj: &[u8], key: &str) -> i32 {
        let pos = find_subslice(obj, key.as_bytes()).unwrap();
        let after = &obj[pos + key.len()..];
        let digits: Vec<u8> = after
            .iter()
            .skip_while(|b| b.is_ascii_whitespace())
            .take_while(|b| b.is_ascii_digit() || **b == b'-')
            .copied()
            .collect();
        std::str::from_utf8(&digits).unwrap().parse().unwrap()
    }

    fn parse_media_box(obj: &[u8]) -> [f32; 4] {
        let pos = find_subslice(obj, b"/MediaBox").unwrap();
        let after = &obj[pos + b"/MediaBox".len()..];
        let open = after.iter().position(|&b| b == b'[').unwrap();
        let close = after[open + 1..].iter().position(|&b| b == b']').unwrap();
        let inner = std::str::from_utf8(&after[open + 1..open + 1 + close]).unwrap();
        let values: Vec<f32> = inner
            .split_ascii_whitespace()
            .map(|token| token.parse::<f32>().unwrap())
            .collect();
        assert_eq!(values.len(), 4);
        [values[0], values[1], values[2], values[3]]
    }

    fn parse_kids(obj: &[u8]) -> Vec<i32> {
        let pos = find_subslice(obj, b"/Kids").unwrap();
        let after = &obj[pos + b"/Kids".len()..];
        let open = after.iter().position(|&b| b == b'[').unwrap();
        let close = after[open + 1..].iter().position(|&b| b == b']').unwrap();
        let inner = std::str::from_utf8(&after[open + 1..open + 1 + close]).unwrap();
        let tokens: Vec<&str> = inner.split_ascii_whitespace().collect();
        assert_eq!(tokens.len() % 3, 0);
        tokens
            .as_chunks::<3>()
            .0
            .iter()
            .map(|entry| {
                assert_eq!(entry[1], "0");
                assert_eq!(entry[2], "R");
                entry[0].parse::<i32>().unwrap()
            })
            .collect()
    }

    fn extract_stream(obj: &[u8]) -> &[u8] {
        let length = usize::try_from(parse_int_entry(obj, "/Length")).unwrap();
        let dict_end = find_subslice(obj, b">>").unwrap();
        let stream_pos = dict_end + 2 + find_subslice(&obj[dict_end + 2..], b"stream").unwrap();
        let mut data_start = stream_pos + b"stream".len();
        if obj.get(data_start) == Some(&b'\r') {
            data_start += 1;
        }
        assert_eq!(obj.get(data_start), Some(&b'\n'));
        data_start += 1;
        let data = &obj[data_start..data_start + length];
        let after = &obj[data_start + length..];
        let trimmed: Vec<u8> = after
            .iter()
            .skip_while(|b| b.is_ascii_whitespace())
            .copied()
            .collect();
        assert!(trimmed.starts_with(b"endstream"));
        data
    }

    fn decompress_stream(obj: &[u8]) -> Vec<u8> {
        let compressed = extract_stream(obj);
        let mut decoder = ZlibDecoder::new(compressed);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).unwrap();
        out
    }

    fn parse_cm_matrix(content: &[u8]) -> [f32; 6] {
        let text = std::str::from_utf8(content).unwrap();
        let tokens: Vec<&str> = text.split_ascii_whitespace().collect();
        let cm_pos = tokens.iter().position(|&token| token == "cm").unwrap();
        assert!(cm_pos >= 6);
        assert!(tokens.windows(2).any(|pair| pair == ["/Picture", "Do"]));
        [
            tokens[cm_pos - 6].parse().unwrap(),
            tokens[cm_pos - 5].parse().unwrap(),
            tokens[cm_pos - 4].parse().unwrap(),
            tokens[cm_pos - 3].parse().unwrap(),
            tokens[cm_pos - 2].parse().unwrap(),
            tokens[cm_pos - 1].parse().unwrap(),
        ]
    }

    #[test]
    fn page_dimensions_preserves_small_and_scales_oversized() {
        for (w, h) in [(0, 100), (100, 0)] {
            assert!(matches!(
                page_dimensions(w, h, None),
                Err(FliqError::InvalidDimensions)
            ));
        }
        for (w, h, expected) in [
            (1, 1, (1., 1.)),
            (595, 842, (595., 842.)),
            (14400, 14400, (595., 595.)),
            (28800, 14400, (842., 421.)),
            (7200, 28800, (210.5, 842.)),
            (20000, 15000, (793.3333, 595.)),
            (20001, 20001, (595., 595.)),
            (14400, 320, (842., 18.7111)),
            (612, 792, (595., 770.)),
        ] {
            let (x, y) = page_dimensions(w, h, None).unwrap();
            assert!((x - expected.0).abs() < 0.001 && (y - expected.1).abs() < 0.001);
        }
        assert_eq!(
            page_dimensions(3000, 2400, Some((300., 300.))).unwrap(),
            (720., 576.)
        );
        assert_eq!(
            page_dimensions(28800, 320, Some((144., 144.))).unwrap(),
            (14400., 160.)
        );
        for dpi in [71., 72., 1201.] {
            assert_eq!(
                page_dimensions(28800, 14400, Some((dpi, dpi))).unwrap(),
                (842., 421.)
            );
        }
    }

    #[test]
    fn jpeg_fallback_and_progressive_scans() {
        let dir = tempfile::tempdir().unwrap();
        for (space, channels) in [
            (mozjpeg::ColorSpace::JCS_CMYK, 4),
            (mozjpeg::ColorSpace::JCS_GRAYSCALE, 1),
            (mozjpeg::ColorSpace::JCS_RGB, 3),
        ] {
            let mut encoder = mozjpeg::Compress::new(space);
            encoder.set_size(32, 24);
            let mut writer = encoder.start_compress(Vec::new()).unwrap();
            writer
                .write_scanlines(&vec![80; 32 * 24 * channels])
                .unwrap();
            let mut data = writer.finish().unwrap();
            let file = dir.path().join("photo.jpg");
            fs::write(&file, &data).unwrap();
            let mut pdf = Vec::new();
            write_to(std::slice::from_ref(&file), &mut pdf).unwrap();
            if channels == 4 {
                assert!(jpeg(&data).is_none());
                assert!(find_subslice(&pdf, b"/FlateDecode").is_some());
                // The print size survives although the picture is stored anew.
                data.splice(
                    2..2,
                    *b"\xff\xe0\0\x10JFIF\0\x01\x01\x01\x01\x2c\x01\x2c\0\0",
                );
                fs::write(&file, &data).unwrap();
                assert_eq!(encode_page_image(&file).unwrap().dpi, Some((300., 300.)));
            } else {
                let start = find_subslice(&data, b"\xff\xda").unwrap();
                assert!(find_subslice(&pdf, &data[start..]).is_some());
                let next = start + 2 + find_subslice(&data[start + 2..], b"\xff\xda").unwrap();
                let mut preview = data[..next].to_vec();
                preview.extend_from_slice(b"\xff\xd9");
                assert!(jpeg(&preview).is_none());
                let mut tagged = data.clone();
                tagged.splice(next..next, *b"\xff\xfe\0\x05GPS");
                assert_eq!(jpeg(&tagged).unwrap().bytes, jpeg(&data).unwrap().bytes);
                assert_eq!(find_subslice(&pdf, b"/DeviceGray").is_some(), channels == 1);
            }
            if channels != 4 {
                let extra = [&data[..], b"\xff\xd8a second picture"].concat();
                assert_eq!(jpeg(&extra).unwrap().bytes, jpeg(&data).unwrap().bytes);
            }
            data.truncate(data.len() - 2);
            assert!(jpeg(&data).is_none());
            fs::write(&file, &data).unwrap();
            pdf.clear();
            let result = write_to(&[file], &mut pdf);
            assert!(result.is_err() || find_subslice(&pdf, b"/FlateDecode").is_some());
        }
    }

    #[test]
    fn mixed_pages_reference_profiles_only_for_dct() {
        use image::{codecs::png::PngEncoder, ImageEncoder};
        use moxcms::{ColorProfile, Layout};
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("sample.png");
        let p3 = ColorProfile::new_display_p3();
        let data = p3.encode().unwrap();
        let mut encoder = PngEncoder::new(File::create(&png).unwrap());
        encoder.set_icc_profile(data.clone()).unwrap();
        let image = RgbaImage::from_pixel(16, 16, Rgba([200, 100, 80, 255]));
        image.write_with_encoder(encoder).unwrap();
        let jpg =
            crate::convert::image::convert(&png, Format::Jpeg, &ImageOptions::default()).unwrap();
        let mut pdf = Vec::new();
        write_to(&[jpg.clone(), png, jpg], &mut pdf).unwrap();
        let (offsets, _) = parse_xref(&pdf);
        assert_eq!(offsets.len(), 14);
        for (bitmap, id) in [(4, 12), (10, 13)] {
            let obj = &pdf[offsets[bitmap]..offsets[bitmap + 1]];
            assert!(find_subslice(obj, format!("/ICCBased {id} 0 R").as_bytes()).is_some());
            assert!(find_subslice(obj, b"/DCTDecode").is_some());
            let profile = &pdf[offsets[id]..];
            assert_eq!(parse_int_entry(profile, "/N"), 3);
            assert_eq!(extract_stream(profile), data);
        }
        let mut expected = [0; 3];
        p3.create_transform_8bit(
            Layout::Rgb,
            &ColorProfile::new_srgb(),
            Layout::Rgb,
            Default::default(),
        )
        .unwrap()
        .transform(&[200, 100, 80], &mut expected)
        .unwrap();
        let obj = &pdf[offsets[7]..offsets[8]];
        assert!(find_subslice(obj, b"/DeviceRGB").is_some());
        assert_eq!(decompress_stream(obj), expected.repeat(256));
    }

    #[test]
    fn only_opaque_lossy_webp_uses_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.webp");
        for (lossless, alpha, dct) in [(true, 255, false), (false, 255, true), (false, 128, false)]
        {
            let pixels = RgbaImage::from_pixel(16, 16, Rgba([20, 60, 90, alpha]));
            let bytes = webp::Encoder::from_rgba(&pixels, 16, 16)
                .encode_simple(lossless, 80.)
                .unwrap();
            fs::write(&path, &*bytes).unwrap();
            let mut pdf = Vec::new();
            write_to(std::slice::from_ref(&path), &mut pdf).unwrap();
            assert_eq!(find_subslice(&pdf, b"/DCTDecode").is_some(), dct);
            assert_eq!(find_subslice(&pdf, b"/FlateDecode").is_some(), !dct);
        }
    }

    #[test]
    fn cancellation_during_first_page_stops_before_bad_second_page() {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        };
        struct CancelOnWrite(Arc<AtomicBool>);
        impl Write for CancelOnWrite {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.store(true, Ordering::Relaxed);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let first = write_png(
            dir.path(),
            "first.png",
            RgbaImage::from_fn(256, 256, |x, y| Rgba([x as u8, y as u8, 0, 255])),
        );
        let bad = dir.path().join("bad.png");
        fs::write(&bad, b"broken").unwrap();
        rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .unwrap()
            .install(|| {
                let flag = Arc::new(AtomicBool::new(false));
                crate::resources::cancel_with(flag.clone());
                let result = write_to(&[first.clone(), bad], CancelOnWrite(flag.clone()));
                assert!(matches!(result, Err(FliqError::Cancelled)));
                flag.store(false, Ordering::Relaxed);
                let result = staged_pages(&first, "-pages", |stage| {
                    fs::write(stage.join("page-001.png"), b"first")?;
                    flag.store(true, Ordering::Relaxed);
                    Ok(())
                });
                assert!(matches!(result, Err(FliqError::Cancelled)));
            });
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn turned_png_swaps_density_axes_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scan.png");
        for turn in 5..=8 {
            let mut encoder = png::Encoder::new(File::create(&path).unwrap(), 300, 75);
            encoder.set_pixel_dims(Some(png::PixelDimensions {
                xppu: 11811,
                yppu: 5906,
                unit: png::Unit::Meter,
            }));
            let mut exif = *b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
            exif[18] = turn;
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_chunk(png::chunk::ChunkType(*b"eXIf"), &exif)
                .unwrap();
            writer.write_image_data(&vec![40; 300 * 75]).unwrap();
            writer.finish().unwrap();
            let mut pdf = Vec::new();
            write_to(std::slice::from_ref(&path), &mut pdf).unwrap();
            assert_eq!(
                parse_media_box(&parse_pdf_objects(&pdf)[3]),
                [0., 0., 36., 72.]
            );
        }
    }

    #[test]
    fn stored_density_sets_physical_size() {
        let mut data = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut data)
            .encode_image(&image::RgbImage::new(300, 150))
            .unwrap();
        let jfif = find_subslice(&data, b"JFIF\0").unwrap();
        data[jfif + 7..jfif + 12].copy_from_slice(&[1, 1, 44, 1, 44]);
        assert_eq!(jpeg(&data).unwrap().dpi, Some((300., 300.)));
        for dpi in [72, 96] {
            data[jfif + 8..jfif + 12].copy_from_slice(&[0, dpi, 0, dpi]);
            assert_eq!(jpeg(&data).unwrap().dpi, None);
        }
        assert_eq!(jpeg_density(&data[..jfif + 9]), None);
        let tiff = b"MM\0*\0\0\0\x08\0\x02\x01\x1a\0\x05\0\0\0\x01\0\0\0\x26\x01\x1b\0\x05\0\0\0\x01\0\0\0\x2e\0\0\0\0\0\0\x01\x2c\0\0\0\x01\0\0\0\x96\0\0\0\x01";
        assert_eq!(exif_density(tiff), Some((300., 150.)));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scan.png");
        let mut encoder = png::Encoder::new(File::create(&path).unwrap(), 300, 150);
        encoder.set_pixel_dims(Some(png::PixelDimensions {
            xppu: 11811,
            yppu: 11811,
            unit: png::Unit::Meter,
        }));
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![40; 300 * 150])
            .unwrap();
        let mut pdf = Vec::new();
        write_to(&[path], &mut pdf).unwrap();
        assert_eq!(
            parse_media_box(&parse_pdf_objects(&pdf)[3]),
            [0., 0., 72., 36.]
        );
    }

    #[test]
    fn streamed_pdf_preserves_xref_ordering_and_small_dimensions() {
        let dir = tempfile::tempdir().unwrap();
        let files = vec![
            write_png(
                dir.path(),
                "third.png",
                RgbaImage::from_pixel(4, 3, Rgba([200, 10, 20, 255])),
            ),
            write_png(
                dir.path(),
                "first.png",
                RgbaImage::from_pixel(7, 5, Rgba([10, 210, 30, 255])),
            ),
            write_png(
                dir.path(),
                "second.png",
                RgbaImage::from_pixel(2, 6, Rgba([20, 30, 220, 255])),
            ),
        ];

        let out_path = dir.path().join("out.pdf");
        let mut out_file = File::create(&out_path).unwrap();
        write(&files, &mut out_file).unwrap();
        drop(out_file);

        let bytes = fs::read(&out_path).unwrap();
        let objects = parse_pdf_objects(&bytes);
        assert_eq!(objects.len(), 12);
        assert_eq!(parse_int_entry(&objects[2], "/Count"), 3);
        assert_eq!(parse_kids(&objects[2]), vec![3, 6, 9]);

        let expected = [
            (3usize, 4i32, 3i32, [200u8, 10, 20]),
            (6usize, 7i32, 5i32, [10u8, 210, 30]),
            (9usize, 2i32, 6i32, [20u8, 30, 220]),
        ];
        for (page_id, w, h, rgb) in expected {
            assert_eq!(
                parse_media_box(&objects[page_id]),
                [0.0, 0.0, w as f32, h as f32]
            );
            assert_eq!(parse_int_entry(&objects[page_id + 1], "/Width"), w);
            assert_eq!(parse_int_entry(&objects[page_id + 1], "/Height"), h);
            let pixels = decompress_stream(&objects[page_id + 1]);
            assert_eq!(pixels.len(), (w * h * 3) as usize);
            assert_eq!(&pixels[..3], &rgb);
            let content = extract_stream(&objects[page_id + 2]);
            assert_eq!(
                parse_cm_matrix(content),
                [w as f32, 0.0, 0.0, h as f32, 0.0, 0.0]
            );
        }
    }

    #[test]
    fn transparent_pixels_composite_over_white_background() {
        let dir = tempfile::tempdir().unwrap();
        let image = RgbaImage::from_raw(
            3,
            1,
            vec![
                10, 20, 30, 0, // fully transparent -> white
                255, 0, 0, 128, // semi-transparent red over white
                12, 34, 56, 255, // opaque
            ],
        )
        .unwrap();
        let path = write_png(dir.path(), "alpha.png", image);

        let mut pdf = Vec::new();
        write_to(&[path], &mut pdf).unwrap();

        let objects = parse_pdf_objects(&pdf);
        assert_eq!(objects.len(), 6);
        let decoded = decompress_stream(&objects[4]);
        assert_eq!(decoded, vec![255, 255, 255, 255, 127, 127, 12, 34, 56]);
    }

    #[test]
    fn oversized_image_fits_landscape_a4() {
        let dir = tempfile::tempdir().unwrap();
        let image = RgbaImage::from_pixel(28_800, 2, Rgba([40, 80, 120, 255]));
        let path = write_png(dir.path(), "wide.png", image);

        let mut pdf = Vec::new();
        write_to(&[path], &mut pdf).unwrap();

        let objects = parse_pdf_objects(&pdf);
        assert_eq!(objects.len(), 6);
        let height = 842_f32 / 14400.;
        assert_eq!(parse_media_box(&objects[3]), [0.0, 0.0, 842., height]);
        assert_eq!(parse_int_entry(&objects[4], "/Width"), 28_800);
        assert_eq!(parse_int_entry(&objects[4], "/Height"), 2);
        let content = extract_stream(&objects[5]);
        assert_eq!(parse_cm_matrix(content), [842., 0.0, 0.0, height, 0.0, 0.0]);
    }

    #[test]
    fn pages_are_saved_by_every_number_of_threads_and_the_first_error_stops() {
        for threads in [0, 1, 3] {
            let saved = Mutex::new(vec![]);
            let save = |path: &Path, page: RgbaImage| {
                std::thread::sleep(std::time::Duration::from_millis(2));
                saved.lock().unwrap().push((path.to_owned(), page.width()));
                Ok(())
            };
            encode_pages(threads, save, |hand_over| {
                for i in 1..=20 {
                    assert!(hand_over(format!("{i:02}").into(), RgbaImage::new(i, 1))?);
                }
                Ok(())
            })
            .unwrap();
            let mut saved = saved.into_inner().unwrap();
            saved.sort();
            let expected: Vec<_> = (1..=20).map(|i| (format!("{i:02}").into(), i)).collect();
            assert_eq!(saved, expected);

            // An error in a page ends the job, and no thread waits forever.
            let drawn = std::cell::Cell::new(0);
            let result = encode_pages(
                threads,
                |_, page| match page.width() {
                    3 => Err(FliqError::InvalidDimensions),
                    _ => Ok(()),
                },
                |hand_over| {
                    for i in 1..=1000 {
                        drawn.set(i);
                        std::thread::sleep(std::time::Duration::from_micros(200));
                        if !hand_over(PathBuf::new(), RgbaImage::new(i, 1))? {
                            break;
                        }
                    }
                    Ok(())
                },
            );
            assert!(matches!(result, Err(FliqError::InvalidDimensions)));
            assert!(drawn.get() < 500, "{threads} {}", drawn.get());

            // So does an error while drawing.
            let result = encode_pages(
                threads,
                |_, _| Ok(()),
                |hand_over| {
                    hand_over(PathBuf::new(), RgbaImage::new(1, 1))?;
                    Err(FliqError::Cancelled)
                },
            );
            assert!(matches!(result, Err(FliqError::Cancelled)));
        }
    }

    #[test]
    fn many_pages_stream_sequentially_with_valid_offsets() {
        let dir = tempfile::tempdir().unwrap();
        let page_count = 25usize;
        let files: Vec<PathBuf> = (0..page_count)
            .map(|i| {
                let width = 10 + i as u32;
                let color = Rgba([(i * 10) as u8, 120, 200, 255]);
                write_png(
                    dir.path(),
                    &format!("page-{i:02}.png"),
                    RgbaImage::from_pixel(width, 8, color),
                )
            })
            .collect();

        let out_path = dir.path().join("many.pdf");
        let mut out_file = File::create(&out_path).unwrap();
        write(&files, &mut out_file).unwrap();
        drop(out_file);

        let bytes = fs::read(&out_path).unwrap();
        let objects = parse_pdf_objects(&bytes);
        assert_eq!(objects.len(), 1 + 2 + page_count * 3);
        assert_eq!(parse_int_entry(&objects[2], "/Count"), page_count as i32);
        let expected_kids: Vec<i32> = (0..page_count as i32).map(|i| 3 + i * 3).collect();
        assert_eq!(parse_kids(&objects[2]), expected_kids);
        assert_eq!(parse_media_box(&objects[3]), [0.0, 0.0, 10.0, 8.0]);
        let last_page_id = 3 + (page_count - 1) * 3;
        assert_eq!(
            parse_media_box(&objects[last_page_id]),
            [0.0, 0.0, (10 + page_count - 1) as f32, 8.0]
        );
    }

    #[test]
    fn empty_input_fails_and_combine_remains_atomic() {
        let mut buf = Vec::new();
        assert!(matches!(
            write_to(&[], &mut buf),
            Err(FliqError::InvalidDimensions)
        ));
        assert!(buf.is_empty());

        let dir = tempfile::tempdir().unwrap();
        let b = write_png(
            dir.path(),
            "b.png",
            RgbaImage::from_pixel(5, 4, Rgba([0, 255, 0, 255])),
        );
        let a = write_png(
            dir.path(),
            "a.png",
            RgbaImage::from_pixel(3, 2, Rgba([255, 0, 0, 255])),
        );
        let output = crate::documents::combine(vec![b, a]).unwrap();
        assert_eq!(output, dir.path().join("a-combined.pdf"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
        let objects = parse_pdf_objects(&fs::read(&output).unwrap());
        assert_eq!(parse_media_box(&objects[3]), [0.0, 0.0, 3.0, 2.0]);
        assert_eq!(parse_media_box(&objects[6]), [0.0, 0.0, 5.0, 4.0]);

        let bad_dir = tempfile::tempdir().unwrap();
        let corrupt = bad_dir.path().join("broken.png");
        fs::write(&corrupt, b"not a valid png").unwrap();
        assert!(crate::documents::combine(vec![corrupt]).is_err());
        assert_eq!(fs::read_dir(bad_dir.path()).unwrap().count(), 1);
    }
}
