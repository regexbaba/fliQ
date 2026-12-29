//! Makes a PDF smaller without changing what its pages show.
use super::password::{failed, plain, verify};
use crate::{
    convert::strips, error::Result, formats::Format, output::write_variant_with,
    resources::check_cancelled,
};
use image::{codecs::jpeg::JpegDecoder, DynamicImage, ImageDecoder};
use lopdf::{content::Content, Dictionary, Document, Object, ObjectId, Stream};
use rayon::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    path::{Path, PathBuf},
};

type Sizes = HashMap<ObjectId, (f64, f64)>;
const CONTENT_LIMIT: usize = 16 * 1024 * 1024;

// Translation has no effect on the lengths of the image's two unit vectors.
#[derive(Clone, Copy)]
struct Matrix(f64, f64, f64, f64);
impl Matrix {
    fn concat(self, values: &[Object]) -> Option<Self> {
        let [a, b, c, d, _, _] = values else {
            return None;
        };
        let (a, b, c, d) = (
            a.as_float_f64().ok()?,
            b.as_float_f64().ok()?,
            c.as_float_f64().ok()?,
            d.as_float_f64().ok()?,
        );
        Some(Self(
            self.0 * a + self.2 * b,
            self.1 * a + self.3 * b,
            self.0 * c + self.2 * d,
            self.1 * c + self.3 * d,
        ))
    }
}

fn resources<'a>(doc: &'a Document, mut page: &'a Dictionary) -> Option<&'a Dictionary> {
    for _ in 0..64 {
        if page.has(b"Resources") {
            return page.get_deref(b"Resources", doc).ok()?.as_dict().ok();
        }
        page = page.get_deref(b"Parent", doc).ok()?.as_dict().ok()?;
    }
    None
}

struct Draws<'a> {
    doc: &'a Document,
    sizes: Sizes,
    remaining: usize,
}
impl Draws<'_> {
    fn walk(&mut self, data: &[u8], res: &Dictionary, mut matrix: Matrix, depth: u8) -> Option<()> {
        if depth > 16 {
            return None;
        }
        self.remaining = self.remaining.checked_sub(data.len())?;
        let mut stack = Vec::new();
        for op in Content::decode_iter(data) {
            let op = op.ok()?;
            match op.operator.as_str() {
                "q" if stack.len() >= 1024 => return None,
                "q" => stack.push(matrix),
                "Q" => matrix = stack.pop()?,
                "cm" => matrix = matrix.concat(&op.operands)?,
                "Do" => {
                    let name = op.operands.first()?.as_name().ok()?;
                    let objects = res.get_deref(b"XObject", self.doc).ok()?.as_dict().ok()?;
                    let (id, obj) = self.doc.dereference(objects.get(name).ok()?).ok()?;
                    let stream = obj.as_stream().ok()?;
                    let d = &stream.dict;
                    match d.get(b"Subtype").ok()?.as_name().ok()? {
                        b"Image" => {
                            let size = self.sizes.entry(id?).or_default();
                            size.0 = size.0.max(matrix.0.hypot(matrix.1));
                            size.1 = size.1.max(matrix.2.hypot(matrix.3));
                        }
                        b"Form" => {
                            let mut m = matrix;
                            if d.has(b"Matrix") {
                                m = m.concat(
                                    d.get_deref(b"Matrix", self.doc).ok()?.as_array().ok()?,
                                )?
                            }
                            let inner = if d.has(b"Resources") {
                                d.get_deref(b"Resources", self.doc).ok()?.as_dict().ok()?
                            } else {
                                res
                            };
                            let bytes = stream
                                .get_plain_content_with_limit(CONTENT_LIMIT.min(self.remaining))
                                .ok()?;
                            self.walk(&bytes, inner, m, depth + 1)?;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Some(())
    }
}

fn drawn_sizes(doc: &Document) -> Result<Sizes> {
    let mut draws = Draws {
        doc,
        sizes: Sizes::new(),
        remaining: 128 * 1024 * 1024,
    };
    for id in doc.page_iter() {
        check_cancelled()?;
        let page = doc.get_dictionary(id).map_err(|_| failed())?;
        let Some(res) = resources(doc, page) else {
            continue;
        };
        let unit = page
            .get_deref(b"UserUnit", doc)
            .and_then(Object::as_float_f64)
            .unwrap_or(1.);
        let Ok(data) = doc.get_page_content_with_limit(id, CONTENT_LIMIT) else {
            return Ok(Sizes::new());
        };
        // An unparsed placement could be larger than every placement seen so far.
        if draws
            .walk(&data, res, Matrix(unit, 0., 0., unit), 0)
            .is_none()
        {
            return Ok(Sizes::new());
        }
    }
    Ok(draws.sizes)
}

fn components(doc: &Document, d: &Dictionary) -> Option<usize> {
    match d.get_deref(b"ColorSpace", doc).ok()? {
        Object::Name(n) if n == b"DeviceRGB" => Some(3),
        Object::Name(n) if n == b"DeviceGray" => Some(1),
        Object::Array(a) if a.len() == 2 && a[0].as_name().ok()? == b"ICCBased" => {
            let profile = doc.dereference(&a[1]).ok()?.1.as_stream().ok()?;
            match profile.dict.get(b"N").ok()?.as_i64().ok()? {
                1 => Some(1),
                3 => Some(3),
                _ => None,
            }
        }
        _ => None,
    }
}

fn replacement(
    doc: &Document,
    s: &Stream,
    size: Option<&(f64, f64)>,
) -> Option<(u32, u32, Vec<u8>)> {
    let d = &s.dict;
    if d.get(b"Subtype").ok()?.as_name().ok()? != b"Image"
        || d.get(b"BitsPerComponent").ok()?.as_i64().ok()? != 8
        || [
            b"ImageMask".as_slice(),
            b"Mask",
            b"Decode",
            b"DecodeParms",
            b"SMaskInData",
            b"F",
            b"Alternates",
            b"Matte",
        ]
        .iter()
        .any(|key| d.has(key))
    {
        return None;
    }
    let n = components(doc, d)?;
    let w = u32::try_from(d.get(b"Width").ok()?.as_i64().ok()?).ok()?;
    let h = u32::try_from(d.get(b"Height").ok()?.as_i64().ok()?).ok()?;
    let area = w.checked_mul(h)?;
    if !(256 * 256..=64_000_000).contains(&area) {
        return None;
    }
    let scale = match size {
        Some(&(x, y)) if x > 0. && y > 0. => (x / w as f64).max(y / h as f64) * 180. / 72.,
        _ => 2400. / w.max(h) as f64,
    }
    .min(1.);
    let width = ((w as f64 * scale).ceil() as u32).max(1);
    let height = ((h as f64 * scale).ceil() as u32).max(1);
    if width.max(height) > 65500 {
        return None;
    }
    let mut img = match s.filters().ok()?.as_slice() {
        [b"DCTDecode"] => {
            let decoder = JpegDecoder::new(Cursor::new(&s.content)).ok()?;
            if decoder.dimensions() != (w, h)
                || decoder.color_type().bytes_per_pixel() as usize != n
            {
                return None;
            }
            DynamicImage::from_decoder(decoder).ok()?
        }
        [b"FlateDecode"] => {
            let len = area as usize * n;
            let pixels = s.decompressed_content_with_limit(len).ok()?;
            if pixels.len() != len {
                return None;
            }
            if n == 1 {
                DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, pixels)?)
            } else {
                DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, pixels)?)
            }
        }
        _ => return None,
    };
    if (w, h) != (width, height) {
        img = crate::convert::scale::exact(&img, width, height).ok()?;
    }
    let mut enc = mozjpeg::Compress::new(if n == 1 {
        mozjpeg::ColorSpace::JCS_GRAYSCALE
    } else {
        mozjpeg::ColorSpace::JCS_RGB
    });
    enc.set_size(width as usize, height as usize);
    enc.set_quality(80.);
    let mut writer = enc.start_compress(Vec::new()).ok()?;
    for piece in strips::split(img.into_bytes(), width as usize * n) {
        writer.write_scanlines(&piece).ok()?;
    }
    let bytes = writer.finish().ok()?;
    (bytes.len() as u64 * 10 <= s.content.len() as u64 * 9).then_some((width, height, bytes))
}

fn optimize(doc: &mut Document) -> Result<()> {
    doc.prune_objects();
    let sizes = drawn_sizes(doc)?;
    let mut masks = HashSet::new();
    let mut streams = Vec::new();
    for (&id, obj) in &doc.objects {
        if let Object::Stream(s) = obj {
            streams.push(id);
            for key in [b"SMask".as_slice(), b"Mask"] {
                if let Ok(mask) = s.dict.get(key).and_then(Object::as_reference) {
                    masks.insert(mask);
                }
            }
        }
    }
    streams.retain(|id| !masks.contains(id));
    let mut rest = streams.as_slice();
    while !rest.is_empty() {
        check_cancelled()?;
        let (now, later) = rest.split_at(together(doc, rest));
        rest = later;
        let read: &Document = doc;
        let updates: Vec<_> = now
            .par_iter()
            .map(|id| {
                let s = read.get_object(*id).and_then(Object::as_stream).ok()?;
                is_image(s).then(|| replacement(doc, s, sizes.get(id)))?
            })
            .collect();
        for (&id, update) in now.iter().zip(updates) {
            check_cancelled()?;
            let s = doc
                .get_object_mut(id)
                .and_then(Object::as_stream_mut)
                .map_err(|_| failed())?;
            let image = is_image(s);
            if let Some((w, h, bytes)) = update {
                s.dict.set("Width", w);
                s.dict.set("Height", h);
                s.dict.set("Filter", "DCTDecode");
                s.set_content(bytes);
            } else if !image && s.allows_compression && !s.dict.has(b"DecodeParms") {
                s.compress().map_err(|_| failed())?;
            }
        }
    }
    Ok(())
}

fn is_image(s: &Stream) -> bool {
    s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Image")
}

/// How many of the streams to work on at a time. Decoded pictures take the
/// memory, so large ones are not held together.
fn together(doc: &Document, streams: &[ObjectId]) -> usize {
    const PIXELS: i64 = 16_000_000;
    let pixels = |id: &ObjectId| {
        let Ok(s) = doc.get_object(*id).and_then(Object::as_stream) else {
            return 0;
        };
        let side = |key| s.dict.get(key).and_then(Object::as_i64).unwrap_or(0).max(0);
        if is_image(s) {
            side(b"Width").saturating_mul(side(b"Height"))
        } else {
            0
        }
    };
    let mut total = 0i64;
    let fitting = streams.iter().take_while(|id| {
        total = total.saturating_add(pixels(id));
        total <= PIXELS
    });
    fitting.count().max(1)
}

pub(crate) fn shrink(input: &Path, windowed: bool) -> Result<PathBuf> {
    let mut doc = plain(input)?;
    let original = input.metadata()?.len();
    optimize(&mut doc)?;
    let mut skipped = false;
    let result = write_variant_with(input, Format::Pdf, "-compressed", |file| {
        doc.save_modern(file).map_err(|_| failed())?;
        drop(doc);
        check_cancelled()?;
        if file.metadata()?.len() as u128 * 100 > original as u128 * 97 {
            // Returning an error here discards the unpublished temporary file.
            skipped = true;
            return Err(failed());
        }
        verify(input, file, None, None, windowed, true)
    });
    if skipped {
        Ok(input.to_owned())
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    #[test]
    fn form_matrix_and_largest_reuse() {
        let mut doc = Document::new();
        let image = doc.add_object(Stream::new(dictionary! {"Subtype"=>"Image"}, vec![]));
        let form=doc.add_object(Stream::new(dictionary!{"Subtype"=>"Form","Matrix"=>vec![0.into(),2.into(),(-3).into(),0.into(),0.into(),0.into()],"Resources"=>dictionary!{"XObject"=>dictionary!{"I"=>image}}},b"/I Do".to_vec()));
        let res = dictionary! {"XObject"=>dictionary!{"F"=>form,"I"=>image}};
        let mut draws = Draws {
            doc: &doc,
            sizes: Sizes::new(),
            remaining: 4096,
        };
        draws
            .walk(
                b"q 10 0 0 20 0 0 cm /F Do Q 50 0 0 10 0 0 cm /I Do",
                &res,
                Matrix(1., 0., 0., 1.),
                0,
            )
            .unwrap();
        assert_eq!(draws.sizes[&image], (50., 30.));
    }

    #[test]
    fn skips_masks_and_unsupported_pixels() {
        let doc = Document::new();
        let mut s = Stream::new(
            dictionary! {"Subtype"=>"Image","Width"=>512,"Height"=>512,"BitsPerComponent"=>8,"ColorSpace"=>"DeviceGray"},
            (0..512 * 512)
                .map(|i| ((i * 31 + i / 1000) % 256) as u8)
                .collect(),
        );
        s.compress().unwrap();
        let mut masked = s.clone();
        masked.dict.set("Mask", vec![0.into(), 255.into()]);
        assert!(replacement(&doc, &masked, None).is_none());
        s.dict.set("ColorSpace", "DeviceCMYK");
        assert!(replacement(&doc, &s, None).is_none());
    }

    #[test]
    fn gray_flate_preserves_soft_mask_and_caps_unknown_size() {
        let mut doc = Document::new();
        let mask = doc.add_object(Stream::new(dictionary! {"Subtype"=>"Image"}, vec![1; 64]));
        let mut seed = 1u32;
        let mut s = Stream::new(
            dictionary! {"Subtype"=>"Image","Width"=>3000,"Height"=>300,"BitsPerComponent"=>8,"ColorSpace"=>"DeviceGray","SMask"=>mask},
            (0..900000)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 26) as u8
                })
                .collect(),
        );
        s.compress().unwrap();
        let id = doc.add_object(s);
        doc.trailer.set("Test", id);
        optimize(&mut doc).unwrap();
        let s = doc.get_object(id).unwrap().as_stream().unwrap();
        assert_eq!(s.dict.get(b"Width").unwrap().as_i64().unwrap(), 2400);
        assert_eq!(s.dict.get(b"SMask").unwrap().as_reference().unwrap(), mask);
        assert_eq!(
            doc.get_object(mask).unwrap().as_stream().unwrap().content,
            vec![1; 64]
        );
        assert_eq!(
            image::load_from_memory(&s.content).unwrap().color(),
            image::ColorType::L8
        );
    }

    #[test]
    fn rejects_damage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.pdf");
        std::fs::write(&path, b"%PDF-1.7\n1 0 obj\n<<\n%%EOF").unwrap();
        assert!(shrink(&path, false).is_err());
    }

    #[test]
    #[ignore = "requires the installed PDFium runtime"]
    fn publication_and_skip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("page.pdf");
        super::super::pdf::write(
            &[PathBuf::from("tests/fixtures/sample.jpg")],
            &mut std::fs::File::create(&path).unwrap(),
        )
        .unwrap();
        let mut doc = plain(&path).unwrap();
        doc.add_object(Stream::new(Dictionary::new(), vec![1; 100_000]));
        doc.save(&path).unwrap();
        let out = shrink(&path, false).unwrap();
        assert_ne!(out, path);
        assert_eq!(shrink(&out, false).unwrap(), out);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
