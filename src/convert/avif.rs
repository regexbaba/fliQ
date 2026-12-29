//! AVIF photos, decoded without help from Windows or another program.
use super::icc;
use super::image::Decoded;
use crate::error::{Code, FliqError, Result};
use image::{DynamicImage, RgbImage, RgbaImage};
use moxcms::ColorProfile;
use rav1d::{
    include::dav1d::{
        data::Dav1dData,
        dav1d::{Dav1dContext, Dav1dLogger, Dav1dSettings},
        headers::{
            DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I422,
            DAV1D_PIXEL_LAYOUT_I444,
        },
        picture::Dav1dPicture,
    },
    src::lib::{
        dav1d_close, dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_flush,
        dav1d_get_picture, dav1d_open, dav1d_picture_unref, dav1d_send_data,
    },
};
use rayon::prelude::*;
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    mem::MaybeUninit,
    ops::Range,
    path::Path,
    ptr::NonNull,
    slice,
};

const MAX_PIXELS: u64 = 128_000_000;
const MAX_META_BYTES: usize = 16 * 1024 * 1024;
const MAX_ITEM_BYTES: usize = 128 * 1024 * 1024;
const MAX_BOX_DEPTH: usize = 16;
const MAX_ITEMS: usize = 65_536;
const MAX_PROPERTIES: usize = 4_096;
const MAX_EXTENTS: usize = 1_024;
const MAX_GRID_TILES: usize = 16_384;
const MAX_DIMG_DEPTH: usize = 4;
const PARALLEL_THRESHOLD: usize = 262_144;

const ALPHA_URN: &str = "urn:mpeg:mpegB:cicp:systems:auxiliary:alpha";
const LEGACY_ALPHA_URN: &str = "urn:mpeg:hevc:2015:auxid:1";

// `rav1d` negates platform `EAGAIN` into `Dav1dResult` without re-exporting it.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
const DAV1D_EAGAIN: i32 = -35;
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "freebsd")))]
const DAV1D_EAGAIN: i32 = -11;

fn damaged(msg: &str) -> FliqError {
    FliqError::document(Code::ImageDamaged, msg)
}

fn variant(msg: &str) -> FliqError {
    FliqError::document(Code::ImageVariant, msg)
}

fn check_dims(w: u32, h: u32) -> Result<(u32, u32)> {
    if w == 0
        || h == 0
        || w > i32::MAX as u32
        || h > i32::MAX as u32
        || u64::from(w) * u64::from(h) > MAX_PIXELS
    {
        return Err(FliqError::InvalidDimensions);
    }
    Ok((w, h))
}

/// The size as shown, or `None` when the file cannot be read.
pub(crate) fn dimensions(path: &Path) -> Option<(u32, u32)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut src = Source::File {
        file: &mut file,
        len,
    };
    dimensions_from_source(&mut src).ok()
}

pub(crate) fn decode(path: &Path) -> Result<Decoded> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut src = Source::File {
        file: &mut file,
        len,
    };
    decode_from_source(&mut src)
}

fn dimensions_from_source(src: &mut Source<'_>) -> Result<(u32, u32)> {
    let meta_bytes = src.read_meta()?;
    let meta = parse_meta(&meta_bytes)?;
    let (w, h, transform) = resolve_dimensions(&meta, &meta_bytes, src)?;
    Ok(if transform.swaps_dimensions() {
        (h, w)
    } else {
        (w, h)
    })
}

fn decode_from_source(src: &mut Source<'_>) -> Result<Decoded> {
    let meta_bytes = src.read_meta()?;
    let meta = parse_meta(&meta_bytes)?;

    let primary_id = meta.primary_id;
    let primary_props = meta.item_props(primary_id)?;
    let alpha_id = meta.find_alpha(primary_id);
    let premultiplied = alpha_id.is_some_and(|aid| meta.is_premultiplied(primary_id, aid));

    // Estimate decoded pixel count to choose single-threaded vs multi-threaded rav1d.
    let expected_pixels = primary_props
        .ispe
        .map_or(0, |(w, h)| u64::from(w) * u64::from(h));
    if let Some((w, h)) = primary_props.ispe {
        check_dims(w, h)?;
    }

    let threads = if expected_pixels >= PARALLEL_THRESHOLD as u64 {
        std::thread::available_parallelism().map_or(2, |n| n.get().min(12)) as i32
    } else {
        2
    };
    let mut decoder = Rav1dDecoder::new(threads)?;

    let channels = if alpha_id.is_some() { 4 } else { 3 };
    let color = decode_color_item(
        &meta,
        &meta_bytes,
        src,
        &mut decoder,
        primary_id,
        primary_props.nclx,
        channels,
        0,
    )?;

    let mut pixels = color.pixels;
    let (w, h) = (color.width, color.height);

    if let Some(aid) = alpha_id {
        let alpha_props = meta.item_props(aid)?;
        decode_alpha_item(
            &meta,
            &meta_bytes,
            src,
            &mut decoder,
            aid,
            alpha_props.nclx,
            &mut pixels,
            w,
            h,
            0,
        )?;
        if premultiplied {
            unpremultiply_rgba(&mut pixels);
        }
    }

    let (pixels, out_w, out_h) = primary_props.transform.apply(pixels, w, h, channels);

    let image = if channels == 4 {
        let buf = RgbaImage::from_raw(out_w, out_h, pixels).ok_or(FliqError::InvalidDimensions)?;
        DynamicImage::ImageRgba8(buf)
    } else {
        let buf = RgbImage::from_raw(out_w, out_h, pixels).ok_or(FliqError::InvalidDimensions)?;
        DynamicImage::ImageRgb8(buf)
    };

    let profile = resolve_profile(&meta_bytes, &primary_props, color.cicp);
    Ok((image, profile))
}

fn resolve_profile(meta_bytes: &[u8], props: &ItemProps, cicp: (u16, u16)) -> Option<Vec<u8>> {
    if let Some(range) = &props.icc {
        let raw = meta_bytes.get(range.clone())?.to_vec();
        return icc::keep(raw);
    }
    // Synthesize Display P3 when nclx/CICP tags SMPTE EG 432-1 primaries with sRGB TRC.
    if cicp == (12, 13) {
        return ColorProfile::new_display_p3()
            .encode()
            .ok()
            .and_then(icc::keep);
    }
    None
}

// ---------------------------------------------------------------------------
// Bounded ISOBMFF / MIAF Container Parser
// ---------------------------------------------------------------------------

enum Source<'a> {
    File {
        file: &'a mut File,
        len: u64,
    },
    #[cfg(test)]
    Slice(&'a [u8]),
}

impl Source<'_> {
    fn len(&self) -> u64 {
        match self {
            Self::File { len, .. } => *len,
            #[cfg(test)]
            Self::Slice(data) => data.len() as u64,
        }
    }

    fn read_exact_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<()> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or_else(|| damaged("box offset overflow"))?;
        if end > self.len() {
            return Err(damaged("unexpected end of AVIF file"));
        }
        match self {
            Self::File { file, .. } => {
                file.seek(SeekFrom::Start(offset))?;
                file.read_exact(buf)
                    .map_err(|_| damaged("truncated AVIF file"))?;
            }
            #[cfg(test)]
            Self::Slice(data) => {
                let start = usize::try_from(offset).map_err(|_| damaged("offset too large"))?;
                let stop = start
                    .checked_add(buf.len())
                    .ok_or_else(|| damaged("offset overflow"))?;
                let slice = data
                    .get(start..stop)
                    .ok_or_else(|| damaged("truncated AVIF"))?;
                buf.copy_from_slice(slice);
            }
        }
        Ok(())
    }

    /// Scan top-level boxes for `ftyp` and `meta` without reading `mdat` or `moov`.
    fn read_meta(&mut self) -> Result<Vec<u8>> {
        let total = self.len();
        if total < 12 {
            return Err(damaged("AVIF file too small"));
        }

        let mut pos = 0_u64;
        let mut saw_ftyp = false;
        let mut meta_bytes: Option<Vec<u8>> = None;
        let mut boxes_seen = 0_usize;

        while pos < total {
            boxes_seen += 1;
            if boxes_seen > 1024 {
                return Err(damaged("too many top-level boxes"));
            }
            if total - pos < 8 {
                return Err(damaged("truncated top-level box header"));
            }
            let mut hdr = [0_u8; 8];
            self.read_exact_at(pos, &mut hdr)?;
            let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
            let box_type = [hdr[4], hdr[5], hdr[6], hdr[7]];

            let (box_size, header_len) = match size32 {
                0 => (total - pos, 8_u64),
                1 => {
                    if total - pos < 16 {
                        return Err(damaged("truncated largesize box header"));
                    }
                    let mut large = [0_u8; 8];
                    self.read_exact_at(pos + 8, &mut large)?;
                    let sz = u64::from_be_bytes(large);
                    if sz < 16 {
                        return Err(damaged("invalid largesize box"));
                    }
                    (sz, 16_u64)
                }
                2..=7 => return Err(damaged("invalid box size")),
                n => (u64::from(n), 8_u64),
            };

            let end = pos
                .checked_add(box_size)
                .ok_or_else(|| damaged("box size overflow"))?;
            if end > total {
                return Err(damaged("box extends past end of file"));
            }
            let payload_start = pos + header_len;
            let payload_len = box_size - header_len;

            match &box_type {
                b"ftyp" => {
                    if payload_len > 4096 {
                        return Err(damaged("ftyp box too large"));
                    }
                    let mut body = vec![0_u8; payload_len as usize];
                    self.read_exact_at(payload_start, &mut body)?;
                    validate_ftyp(&body)?;
                    saw_ftyp = true;
                }
                b"meta" => {
                    if payload_len < 4 {
                        return Err(damaged("meta box too small"));
                    }
                    if payload_len > MAX_META_BYTES as u64 {
                        return Err(FliqError::InvalidDimensions);
                    }
                    let mut body = vec![0_u8; payload_len as usize];
                    self.read_exact_at(payload_start, &mut body)?;
                    meta_bytes = Some(body);
                }
                _ => {}
            }

            if saw_ftyp && meta_bytes.is_some() {
                break;
            }
            pos = end;
        }

        if !saw_ftyp {
            return Err(damaged("missing ftyp box"));
        }
        meta_bytes.ok_or_else(|| damaged("missing meta box"))
    }
}

fn validate_ftyp(body: &[u8]) -> Result<()> {
    if body.len() < 8 {
        return Err(damaged("truncated ftyp box"));
    }
    let major = &body[0..4];
    let is_avif = |b: &[u8]| matches!(b, b"avif" | b"avis");
    let has_avif = is_avif(major)
        || body
            .get(8..)
            .is_some_and(|rest| rest.as_chunks::<4>().0.iter().any(|b| is_avif(b)));
    if !has_avif {
        return Err(variant("container is not AVIF"));
    }
    Ok(())
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| damaged("cursor overflow"))?;
        let slice = self
            .buf
            .get(self.pos..end)
            .ok_or_else(|| damaged("unexpected end of box"))?;
        self.pos = end;
        Ok(slice)
    }

    fn skip(&mut self, n: usize) -> Result<()> {
        let _ = self.take(n)?;
        Ok(())
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64> {
        let b = self.take(8)?;
        Ok(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn uint(&mut self, bytes: u8) -> Result<u64> {
        match bytes {
            0 => Ok(0),
            4 => Ok(u64::from(self.u32()?)),
            8 => self.u64(),
            _ => Err(damaged("invalid iloc integer width")),
        }
    }

    fn fourcc(&mut self) -> Result<[u8; 4]> {
        let b = self.take(4)?;
        Ok([b[0], b[1], b[2], b[3]])
    }

    fn fullbox(&mut self) -> Result<(u8, u32)> {
        let v = self.u32()?;
        Ok(((v >> 24) as u8, v & 0x00FF_FFFF))
    }

    fn cstr(&mut self) -> Result<&'a str> {
        let rest = self.buf.get(self.pos..).unwrap_or(&[]);
        let nul = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| damaged("unterminated string in box"))?;
        let text = std::str::from_utf8(&rest[..nul]).map_err(|_| damaged("invalid UTF-8"))?;
        self.pos += nul + 1;
        Ok(text)
    }
}

struct ChildBox {
    kind: [u8; 4],
    range: Range<usize>,
}

/// Iterate child boxes inside `meta_bytes[range]` with strict bounds checks.
fn child_boxes(meta_bytes: &[u8], range: Range<usize>, depth: usize) -> Result<Vec<ChildBox>> {
    if depth > MAX_BOX_DEPTH {
        return Err(damaged("box nesting depth exceeded"));
    }
    let mut out = Vec::new();
    let mut pos = range.start;
    let limit = range.end;
    while pos < limit {
        if out.len() >= MAX_ITEMS {
            return Err(damaged("too many child boxes"));
        }
        if limit - pos < 8 {
            return Err(damaged("truncated child box header"));
        }
        let b = &meta_bytes[pos..pos + 8];
        let size32 = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        let kind = [b[4], b[5], b[6], b[7]];
        let (box_size, header_len) = match size32 {
            0 => ((limit - pos) as u64, 8_u64),
            1 => {
                if limit - pos < 16 {
                    return Err(damaged("truncated child largesize header"));
                }
                let lb = &meta_bytes[pos + 8..pos + 16];
                let sz =
                    u64::from_be_bytes([lb[0], lb[1], lb[2], lb[3], lb[4], lb[5], lb[6], lb[7]]);
                if sz < 16 {
                    return Err(damaged("invalid child largesize"));
                }
                (sz, 16_u64)
            }
            2..=7 => return Err(damaged("invalid child box size")),
            n => (u64::from(n), 8_u64),
        };
        let box_size = usize::try_from(box_size).map_err(|_| damaged("box size overflow"))?;
        let header_len = header_len as usize;
        let end = pos
            .checked_add(box_size)
            .ok_or_else(|| damaged("box end overflow"))?;
        if end > limit {
            return Err(damaged("child box extends past parent"));
        }
        let mut body_start = pos + header_len;
        if kind == *b"uuid" {
            body_start = body_start
                .checked_add(16)
                .filter(|&s| s <= end)
                .ok_or_else(|| damaged("truncated uuid box"))?;
        }
        out.push(ChildBox {
            kind,
            range: body_start..end,
        });
        pos = end;
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug)]
struct Nclx {
    primaries: u16,
    transfer: u16,
    matrix: u16,
    full_range: bool,
}

#[derive(Clone, Debug)]
enum Property {
    Ispe(u32, u32),
    Nclx(Nclx),
    Icc(Range<usize>),
    Pixi,
    Av1c,
    Irot(u8),
    Imir(u8),
    Clap,
    AuxC(bool),
    Unknown,
}

#[derive(Clone, Copy, Debug)]
struct ItemInfo {
    kind: [u8; 4],
    protection_index: u16,
}

#[derive(Clone, Debug)]
struct ItemLocation {
    construction_method: u8,
    data_ref_index: u16,
    base_offset: u64,
    extents: Vec<(u64, Option<u64>)>,
}

struct Meta {
    primary_id: u32,
    items: HashMap<u32, ItemInfo>,
    locations: HashMap<u32, ItemLocation>,
    properties: Vec<Property>,
    associations: HashMap<u32, Vec<(bool, u16)>>,
    dimg: HashMap<u32, Vec<u32>>,
    auxl: Vec<(u32, u32)>,
    prem: Vec<(u32, u32)>,
    idat: Option<Range<usize>>,
}

#[derive(Default)]
struct ItemProps {
    ispe: Option<(u32, u32)>,
    nclx: Option<Nclx>,
    icc: Option<Range<usize>>,
    transform: Transform,
    is_alpha_aux: bool,
}

impl Meta {
    fn item_props(&self, item_id: u32) -> Result<ItemProps> {
        let mut props = ItemProps::default();
        let Some(assocs) = self.associations.get(&item_id) else {
            return Ok(props);
        };
        for &(essential, index) in assocs {
            if index == 0 {
                continue;
            }
            let prop = self
                .properties
                .get(usize::from(index - 1))
                .ok_or_else(|| damaged("ipma property index out of range"))?;
            match prop {
                Property::Ispe(w, h) => props.ispe = Some((*w, *h)),
                Property::Nclx(nclx) => props.nclx = Some(*nclx),
                Property::Icc(range) => props.icc = Some(range.clone()),
                Property::Irot(angle) => props.transform.apply_irot(*angle),
                Property::Imir(axis) => props.transform.apply_imir(*axis),
                Property::AuxC(is_alpha) => props.is_alpha_aux = *is_alpha,
                Property::Pixi | Property::Av1c | Property::Clap => {}
                Property::Unknown => {
                    if essential {
                        return Err(variant("unsupported essential AVIF property"));
                    }
                }
            }
        }
        Ok(props)
    }

    fn find_alpha(&self, target_id: u32) -> Option<u32> {
        for &(aux_id, to_id) in &self.auxl {
            if to_id == target_id && self.item_props(aux_id).ok().is_some_and(|p| p.is_alpha_aux) {
                return Some(aux_id);
            }
        }
        None
    }

    fn is_premultiplied(&self, color_id: u32, alpha_id: u32) -> bool {
        self.prem.contains(&(color_id, alpha_id))
    }

    fn read_item_bytes(
        &self,
        meta_bytes: &[u8],
        src: &mut Source<'_>,
        item_id: u32,
    ) -> Result<Vec<u8>> {
        let info = self
            .items
            .get(&item_id)
            .ok_or_else(|| damaged("missing item in iinf"))?;
        if info.protection_index != 0 {
            return Err(variant("encrypted AVIF item is not supported"));
        }
        let loc = self
            .locations
            .get(&item_id)
            .ok_or_else(|| damaged("missing item location in iloc"))?;
        if loc.data_ref_index != 0 {
            return Err(variant("external AVIF data reference is not supported"));
        }

        let mut data = Vec::new();
        match loc.construction_method {
            0 => {
                let file_len = src.len();
                for &(ext_off, ext_len) in &loc.extents {
                    let start = loc
                        .base_offset
                        .checked_add(ext_off)
                        .ok_or_else(|| damaged("iloc file offset overflow"))?;
                    let len = match ext_len {
                        Some(l) => l,
                        None => file_len
                            .checked_sub(start)
                            .ok_or_else(|| damaged("iloc extent starts past EOF"))?,
                    };
                    let len_usize =
                        usize::try_from(len).map_err(|_| FliqError::InvalidDimensions)?;
                    let new_total = data
                        .len()
                        .checked_add(len_usize)
                        .ok_or(FliqError::InvalidDimensions)?;
                    if new_total > MAX_ITEM_BYTES {
                        return Err(FliqError::InvalidDimensions);
                    }
                    let old_len = data.len();
                    data.resize(new_total, 0);
                    src.read_exact_at(start, &mut data[old_len..])?;
                }
            }
            1 => {
                let idat_range = self
                    .idat
                    .as_ref()
                    .ok_or_else(|| damaged("iloc uses idat without an idat box"))?;
                let idat = meta_bytes
                    .get(idat_range.clone())
                    .ok_or_else(|| damaged("invalid idat range"))?;
                for &(ext_off, ext_len) in &loc.extents {
                    let start = loc
                        .base_offset
                        .checked_add(ext_off)
                        .and_then(|v| usize::try_from(v).ok())
                        .ok_or_else(|| damaged("iloc idat offset overflow"))?;
                    let len = match ext_len {
                        Some(l) => usize::try_from(l).map_err(|_| FliqError::InvalidDimensions)?,
                        None => idat
                            .len()
                            .checked_sub(start)
                            .ok_or_else(|| damaged("iloc idat extent past end"))?,
                    };
                    let end = start
                        .checked_add(len)
                        .ok_or_else(|| damaged("iloc idat end overflow"))?;
                    let slice = idat
                        .get(start..end)
                        .ok_or_else(|| damaged("iloc idat extent out of bounds"))?;
                    if data.len().saturating_add(slice.len()) > MAX_ITEM_BYTES {
                        return Err(FliqError::InvalidDimensions);
                    }
                    data.extend_from_slice(slice);
                }
            }
            _ => return Err(variant("unsupported iloc construction method")),
        }
        Ok(data)
    }
}

fn parse_meta(meta_bytes: &[u8]) -> Result<Meta> {
    let mut cur = Cursor::new(meta_bytes);
    let (version, _flags) = cur.fullbox()?;
    if version != 0 {
        return Err(variant("unsupported meta box version"));
    }

    let mut primary_id: Option<u32> = None;
    let mut items = HashMap::new();
    let mut locations = HashMap::new();
    let mut properties = Vec::new();
    let mut associations: HashMap<u32, Vec<(bool, u16)>> = HashMap::new();
    let mut dimg: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut auxl = Vec::new();
    let mut prem = Vec::new();
    let mut idat = None;

    for child in child_boxes(meta_bytes, cur.pos..meta_bytes.len(), 1)? {
        let body = &meta_bytes[child.range.clone()];
        match &child.kind {
            b"hdlr" => {
                let mut c = Cursor::new(body);
                let _ = c.fullbox()?;
                let _pre_defined = c.u32()?;
                let handler = c.fourcc()?;
                if handler != *b"pict" {
                    return Err(variant("meta handler is not pict"));
                }
            }
            b"pitm" => {
                let mut c = Cursor::new(body);
                let (ver, _) = c.fullbox()?;
                primary_id = Some(if ver == 0 {
                    u32::from(c.u16()?)
                } else {
                    c.u32()?
                });
            }
            b"iinf" => {
                parse_iinf(meta_bytes, child.range, &mut items)?;
            }
            b"iloc" => {
                parse_iloc(body, &mut locations)?;
            }
            b"iprp" => {
                parse_iprp(meta_bytes, child.range, &mut properties, &mut associations)?;
            }
            b"iref" => {
                parse_iref(meta_bytes, child.range, &mut dimg, &mut auxl, &mut prem)?;
            }
            b"idat" => {
                idat = Some(child.range);
            }
            _ => {}
        }
    }

    let primary_id = primary_id.ok_or_else(|| damaged("missing pitm box"))?;
    Ok(Meta {
        primary_id,
        items,
        locations,
        properties,
        associations,
        dimg,
        auxl,
        prem,
        idat,
    })
}

fn parse_iinf(
    meta_bytes: &[u8],
    range: Range<usize>,
    items: &mut HashMap<u32, ItemInfo>,
) -> Result<()> {
    let mut c = Cursor::new(&meta_bytes[range.clone()]);
    let (ver, _) = c.fullbox()?;
    let count = if ver == 0 {
        usize::from(c.u16()?)
    } else {
        usize::try_from(c.u32()?).map_err(|_| damaged("iinf count overflow"))?
    };
    if count > MAX_ITEMS {
        return Err(damaged("too many items in iinf"));
    }
    let children_start = range.start + c.pos;
    for child in child_boxes(meta_bytes, children_start..range.end, 2)? {
        if child.kind != *b"infe" {
            continue;
        }
        let mut ic = Cursor::new(&meta_bytes[child.range]);
        let (iver, _) = ic.fullbox()?;
        let item_id = match iver {
            2 => u32::from(ic.u16()?),
            3 => ic.u32()?,
            0 | 1 => continue,
            _ => return Err(variant("unsupported infe version")),
        };
        let protection_index = ic.u16()?;
        let kind = ic.fourcc()?;
        if items.len() >= MAX_ITEMS {
            return Err(damaged("too many infe entries"));
        }
        items.insert(
            item_id,
            ItemInfo {
                kind,
                protection_index,
            },
        );
    }
    Ok(())
}

fn parse_iloc(body: &[u8], locations: &mut HashMap<u32, ItemLocation>) -> Result<()> {
    let mut c = Cursor::new(body);
    let (ver, _) = c.fullbox()?;
    if ver > 2 {
        return Err(variant("unsupported iloc version"));
    }
    let b0 = c.u8()?;
    let b1 = c.u8()?;
    let offset_size = b0 >> 4;
    let length_size = b0 & 0x0F;
    let base_offset_size = b1 >> 4;
    let index_size = if ver == 1 || ver == 2 { b1 & 0x0F } else { 0 };
    for width in [offset_size, length_size, base_offset_size, index_size] {
        if !matches!(width, 0 | 4 | 8) {
            return Err(damaged("invalid iloc field size"));
        }
    }

    let item_count = if ver < 2 {
        usize::from(c.u16()?)
    } else {
        usize::try_from(c.u32()?).map_err(|_| damaged("iloc item_count overflow"))?
    };
    if item_count > MAX_ITEMS {
        return Err(damaged("too many items in iloc"));
    }

    for _ in 0..item_count {
        let item_id = if ver < 2 {
            u32::from(c.u16()?)
        } else {
            c.u32()?
        };
        let construction_method = if ver == 1 || ver == 2 {
            (c.u16()? & 0x0F) as u8
        } else {
            0
        };
        let data_ref_index = c.u16()?;
        let base_offset = c.uint(base_offset_size)?;
        let extent_count = usize::from(c.u16()?);
        if extent_count > MAX_EXTENTS {
            return Err(damaged("too many extents in iloc item"));
        }
        let per_extent =
            usize::from(index_size) + usize::from(offset_size) + usize::from(length_size);
        if extent_count.saturating_mul(per_extent) > c.remaining() {
            return Err(damaged("truncated iloc extents"));
        }
        let mut extents = Vec::with_capacity(extent_count);
        for _ in 0..extent_count {
            if ver == 1 || ver == 2 {
                let _ = c.uint(index_size)?;
            }
            let ext_off = c.uint(offset_size)?;
            let ext_len = if length_size == 0 {
                None
            } else {
                Some(c.uint(length_size)?)
            };
            extents.push((ext_off, ext_len));
        }
        locations.insert(
            item_id,
            ItemLocation {
                construction_method,
                data_ref_index,
                base_offset,
                extents,
            },
        );
    }
    Ok(())
}

fn parse_iprp(
    meta_bytes: &[u8],
    range: Range<usize>,
    properties: &mut Vec<Property>,
    associations: &mut HashMap<u32, Vec<(bool, u16)>>,
) -> Result<()> {
    for child in child_boxes(meta_bytes, range, 2)? {
        match &child.kind {
            b"ipco" => {
                for pbox in child_boxes(meta_bytes, child.range, 3)? {
                    if properties.len() >= MAX_PROPERTIES {
                        return Err(damaged("too many properties in ipco"));
                    }
                    properties.push(parse_property(meta_bytes, pbox)?);
                }
            }
            b"ipma" => {
                parse_ipma(&meta_bytes[child.range], associations)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn parse_property(meta_bytes: &[u8], pbox: ChildBox) -> Result<Property> {
    let body = &meta_bytes[pbox.range.clone()];
    match &pbox.kind {
        b"ispe" => {
            let mut c = Cursor::new(body);
            let _ = c.fullbox()?;
            let w = c.u32()?;
            let h = c.u32()?;
            Ok(Property::Ispe(w, h))
        }
        b"colr" => {
            let mut c = Cursor::new(body);
            let colour_type = c.fourcc()?;
            match &colour_type {
                b"nclx" => {
                    let primaries = c.u16()?;
                    let transfer = c.u16()?;
                    let matrix = c.u16()?;
                    let full_range = (c.u8()? & 0x80) != 0;
                    Ok(Property::Nclx(Nclx {
                        primaries,
                        transfer,
                        matrix,
                        full_range,
                    }))
                }
                b"prof" | b"rICC" => {
                    let icc_range = (pbox.range.start + 4)..pbox.range.end;
                    if icc_range.len() <= icc::MAX_SIZE {
                        Ok(Property::Icc(icc_range))
                    } else {
                        Ok(Property::Unknown)
                    }
                }
                _ => Ok(Property::Unknown),
            }
        }
        b"pixi" => {
            let mut c = Cursor::new(body);
            let _ = c.fullbox()?;
            let n = usize::from(c.u8()?);
            c.skip(n)?;
            Ok(Property::Pixi)
        }
        b"av1C" => {
            if body.len() < 4 || (body[0] & 0x80) == 0 || (body[0] & 0x7F) != 1 {
                return Err(damaged("invalid av1C property"));
            }
            Ok(Property::Av1c)
        }
        b"irot" => {
            if body.is_empty() {
                return Err(damaged("empty irot property"));
            }
            Ok(Property::Irot(body[0] & 0x03))
        }
        b"imir" => {
            if body.is_empty() {
                return Err(damaged("empty imir property"));
            }
            Ok(Property::Imir(body[0] & 0x01))
        }
        b"clap" => {
            if body.len() < 32 {
                return Err(damaged("truncated clap property"));
            }
            Ok(Property::Clap)
        }
        b"auxC" => {
            let mut c = Cursor::new(body);
            let _ = c.fullbox()?;
            let urn = c.cstr()?;
            Ok(Property::AuxC(urn == ALPHA_URN || urn == LEGACY_ALPHA_URN))
        }
        _ => Ok(Property::Unknown),
    }
}

fn parse_ipma(body: &[u8], associations: &mut HashMap<u32, Vec<(bool, u16)>>) -> Result<()> {
    let mut c = Cursor::new(body);
    let (ver, flags) = c.fullbox()?;
    let large_index = (flags & 1) != 0;
    let entry_count = usize::try_from(c.u32()?).map_err(|_| damaged("ipma count overflow"))?;
    if entry_count > MAX_ITEMS {
        return Err(damaged("too many entries in ipma"));
    }
    for _ in 0..entry_count {
        let item_id = if ver == 0 {
            u32::from(c.u16()?)
        } else {
            c.u32()?
        };
        let count = usize::from(c.u8()?);
        let entry = associations.entry(item_id).or_default();
        if entry.len().saturating_add(count) > MAX_PROPERTIES {
            return Err(damaged("too many property associations"));
        }
        for _ in 0..count {
            let (essential, idx) = if large_index {
                let v = c.u16()?;
                ((v & 0x8000) != 0, v & 0x7FFF)
            } else {
                let v = c.u8()?;
                ((v & 0x80) != 0, u16::from(v & 0x7F))
            };
            entry.push((essential, idx));
        }
    }
    Ok(())
}

fn parse_iref(
    meta_bytes: &[u8],
    range: Range<usize>,
    dimg: &mut HashMap<u32, Vec<u32>>,
    auxl: &mut Vec<(u32, u32)>,
    prem: &mut Vec<(u32, u32)>,
) -> Result<()> {
    let mut c = Cursor::new(&meta_bytes[range.clone()]);
    let (ver, _) = c.fullbox()?;
    if ver > 1 {
        return Err(variant("unsupported iref version"));
    }
    let children_start = range.start + c.pos;
    for child in child_boxes(meta_bytes, children_start..range.end, 2)? {
        let mut rc = Cursor::new(&meta_bytes[child.range]);
        let from_id = if ver == 0 {
            u32::from(rc.u16()?)
        } else {
            rc.u32()?
        };
        let ref_count = usize::from(rc.u16()?);
        let id_bytes = if ver == 0 { 2 } else { 4 };
        if ref_count.saturating_mul(id_bytes) > rc.remaining() {
            return Err(damaged("truncated iref entries"));
        }
        if ref_count > MAX_GRID_TILES {
            return Err(damaged("too many iref references"));
        }
        let mut to_ids = Vec::with_capacity(ref_count);
        for _ in 0..ref_count {
            let to_id = if ver == 0 {
                u32::from(rc.u16()?)
            } else {
                rc.u32()?
            };
            to_ids.push(to_id);
        }
        match &child.kind {
            b"dimg" => {
                let entry = dimg.entry(from_id).or_default();
                if entry.len().saturating_add(to_ids.len()) > MAX_GRID_TILES {
                    return Err(damaged("too many dimg tiles"));
                }
                entry.extend(to_ids);
            }
            b"auxl" => {
                for to_id in to_ids {
                    if auxl.len() >= MAX_ITEMS {
                        return Err(damaged("too many auxl references"));
                    }
                    auxl.push((from_id, to_id));
                }
            }
            b"prem" => {
                for to_id in to_ids {
                    if prem.len() >= MAX_ITEMS {
                        return Err(damaged("too many prem references"));
                    }
                    prem.push((from_id, to_id));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

struct GridDesc {
    rows: u32,
    cols: u32,
    width: u32,
    height: u32,
}

fn parse_grid(bytes: &[u8]) -> Result<GridDesc> {
    let mut c = Cursor::new(bytes);
    let version = c.u8()?;
    if version != 0 {
        return Err(variant("unsupported AVIF grid version"));
    }
    let flags = c.u8()?;
    let rows = u32::from(c.u8()?) + 1;
    let cols = u32::from(c.u8()?) + 1;
    let (width, height) = if (flags & 1) == 0 {
        (u32::from(c.u16()?), u32::from(c.u16()?))
    } else {
        (c.u32()?, c.u32()?)
    };
    let (width, height) = check_dims(width, height)?;
    let count = rows
        .checked_mul(cols)
        .ok_or_else(|| damaged("grid tile count overflow"))?;
    if count as usize > MAX_GRID_TILES {
        return Err(damaged("grid has too many tiles"));
    }
    Ok(GridDesc {
        rows,
        cols,
        width,
        height,
    })
}

fn resolve_dimensions(
    meta: &Meta,
    meta_bytes: &[u8],
    src: &mut Source<'_>,
) -> Result<(u32, u32, Transform)> {
    let props = meta.item_props(meta.primary_id)?;
    if let Some((w, h)) = props.ispe {
        let (w, h) = check_dims(w, h)?;
        return Ok((w, h, props.transform));
    }
    // Fallback when primary item omits ispe (e.g. grid descriptor or iden chain).
    let info = meta
        .items
        .get(&meta.primary_id)
        .ok_or_else(|| damaged("missing primary item in iinf"))?;
    match &info.kind {
        b"grid" => {
            let payload = meta.read_item_bytes(meta_bytes, src, meta.primary_id)?;
            let grid = parse_grid(&payload)?;
            Ok((grid.width, grid.height, props.transform))
        }
        b"iden" => {
            let targets = meta
                .dimg
                .get(&meta.primary_id)
                .ok_or_else(|| damaged("iden missing dimg target"))?;
            let &target = targets.first().ok_or_else(|| damaged("empty iden dimg"))?;
            let tprops = meta.item_props(target)?;
            let (w, h) = tprops
                .ispe
                .ok_or_else(|| damaged("missing ispe on primary item"))?;
            let (w, h) = check_dims(w, h)?;
            Ok((w, h, props.transform))
        }
        _ => Err(damaged("missing ispe on primary item")),
    }
}

// ---------------------------------------------------------------------------
// Dihedral Orientation Composition (irot + imir in ipma order)
// ---------------------------------------------------------------------------

/// 2x2 signed permutation matrix acting on centered image coordinates `(x right, y down)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Transform {
    m: [[i8; 2]; 2],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            m: [[1, 0], [0, 1]],
        }
    }
}

impl Transform {
    fn mul(a: [[i8; 2]; 2], b: [[i8; 2]; 2]) -> [[i8; 2]; 2] {
        [
            [
                a[0][0] * b[0][0] + a[0][1] * b[1][0],
                a[0][0] * b[0][1] + a[0][1] * b[1][1],
            ],
            [
                a[1][0] * b[0][0] + a[1][1] * b[1][0],
                a[1][0] * b[0][1] + a[1][1] * b[1][1],
            ],
        ]
    }

    /// ISO/IEC 23008-12 `irot`: counter-clockwise by `angle * 90` degrees.
    fn apply_irot(&mut self, angle: u8) {
        let r = match angle & 3 {
            0 => return,
            1 => [[0, 1], [-1, 0]],
            2 => [[-1, 0], [0, -1]],
            _ => [[0, -1], [1, 0]],
        };
        self.m = Self::mul(r, self.m);
    }

    /// ISO/IEC 23008-12 `imir`: 0 = vertical flip (top-bottom), 1 = horizontal flip (left-right).
    fn apply_imir(&mut self, axis: u8) {
        let f = if (axis & 1) == 0 {
            [[1, 0], [0, -1]]
        } else {
            [[-1, 0], [0, 1]]
        };
        self.m = Self::mul(f, self.m);
    }

    fn swaps_dimensions(&self) -> bool {
        self.m[0][0] == 0
    }

    fn apply(&self, mut pixels: Vec<u8>, w: u32, h: u32, channels: usize) -> (Vec<u8>, u32, u32) {
        let (wu, hu) = (w as usize, h as usize);
        match self.m {
            [[1, 0], [0, 1]] => (pixels, w, h),
            [[-1, 0], [0, 1]] => {
                // Horizontal flip in place.
                let row_bytes = wu * channels;
                for row in pixels.chunks_exact_mut(row_bytes) {
                    for x in 0..wu / 2 {
                        let a = x * channels;
                        let b = (wu - 1 - x) * channels;
                        for c in 0..channels {
                            row.swap(a + c, b + c);
                        }
                    }
                }
                (pixels, w, h)
            }
            [[1, 0], [0, -1]] => {
                // Vertical flip in place.
                let row_bytes = wu * channels;
                for y in 0..hu / 2 {
                    let (top, rest) = pixels.split_at_mut((hu - 1 - y) * row_bytes);
                    let a = &mut top[y * row_bytes..(y + 1) * row_bytes];
                    let b = &mut rest[..row_bytes];
                    a.swap_with_slice(b);
                }
                (pixels, w, h)
            }
            [[-1, 0], [0, -1]] => {
                // 180-degree rotation in place.
                let count = wu * hu;
                for i in 0..count / 2 {
                    let a = i * channels;
                    let b = (count - 1 - i) * channels;
                    for c in 0..channels {
                        pixels.swap(a + c, b + c);
                    }
                }
                (pixels, w, h)
            }
            m => {
                // Off-diagonal transforms swap width and height.
                let out_w = hu;
                let mut out = vec![0_u8; pixels.len()];
                let src_stride = wu * channels;
                let dst_stride = out_w * channels;
                for y in 0..hu {
                    let src_row = &pixels[y * src_stride..(y + 1) * src_stride];
                    let dx = if m[0][1] > 0 { y } else { hu - 1 - y };
                    for x in 0..wu {
                        let dy = if m[1][0] > 0 { x } else { wu - 1 - x };
                        let src_off = x * channels;
                        let dst_off = dy * dst_stride + dx * channels;
                        out[dst_off..dst_off + channels]
                            .copy_from_slice(&src_row[src_off..src_off + channels]);
                    }
                }
                (out, h, w)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Safe `rav1d` Wrapper
// ---------------------------------------------------------------------------

struct Rav1dDecoder {
    ctx: Option<Dav1dContext>,
    used: bool,
}

impl Rav1dDecoder {
    fn new(threads: i32) -> Result<Self> {
        let mut settings = MaybeUninit::<Dav1dSettings>::uninit();
        // SAFETY: `settings` points to valid writable storage for `Dav1dSettings`.
        unsafe { dav1d_default_settings(NonNull::from(&mut settings).cast()) };
        // SAFETY: `dav1d_default_settings` initializes all fields.
        let mut settings = unsafe { settings.assume_init() };
        // `rav1d` 1.1.0 panics in `on_error` when `fc.len() == 1` on corrupt frames;
        // keeping `max_frame_delay = 2` and `n_threads >= 2` routes errors cleanly.
        settings.n_threads = threads.clamp(2, 32);
        settings.max_frame_delay = 2;
        settings.frame_size_limit = MAX_PIXELS as u32;
        // SAFETY: `None` callback disables stderr logging without dereferencing any cookie.
        settings.logger = unsafe { Dav1dLogger::new(None, None) };

        let mut ctx: Option<Dav1dContext> = None;
        // SAFETY: both pointers reference initialized stack variables for the call duration.
        let res = unsafe { dav1d_open(NonNull::new(&mut ctx), NonNull::new(&mut settings)) };
        if res.0 != 0 || ctx.is_none() {
            return Err(damaged("failed to initialize AV1 decoder"));
        }
        Ok(Self { ctx, used: false })
    }

    fn decode_frame(&mut self, bytes: &[u8]) -> Result<OwnedPicture> {
        if bytes.is_empty() {
            return Err(damaged("empty AV1 bitstream"));
        }
        if bytes.len() > MAX_ITEM_BYTES {
            return Err(FliqError::InvalidDimensions);
        }
        let ctx = self.ctx.ok_or_else(|| damaged("AV1 decoder closed"))?;
        if self.used {
            // SAFETY: `ctx` is an open context owned by `self`.
            unsafe { dav1d_flush(ctx) };
        }
        self.used = true;

        let mut data = OwnedData(Dav1dData::default());
        // SAFETY: `data.0` is a valid `Dav1dData` initialized to default.
        let ptr = unsafe { dav1d_data_create(NonNull::new(&mut data.0), bytes.len()) };
        if ptr.is_null() {
            return Err(damaged("failed to allocate AV1 input buffer"));
        }
        // SAFETY: `dav1d_data_create` returned non-null writable memory of `bytes.len()` bytes.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len()) };

        let mut has_data = true;
        let mut empty_drains = 0_u8;
        for _ in 0..64 {
            if has_data {
                // SAFETY: `ctx` is open and `data.0` is valid.
                let send = unsafe { dav1d_send_data(Some(ctx), NonNull::new(&mut data.0)) };
                if send.0 == 0 {
                    has_data = false;
                } else if send.0 != DAV1D_EAGAIN {
                    return Err(damaged("damaged AV1 bitstream"));
                }
            }

            let mut pic = OwnedPicture(Dav1dPicture::default());
            // SAFETY: `ctx` is open and `pic.0` is writable.
            let get = unsafe { dav1d_get_picture(Some(ctx), NonNull::new(&mut pic.0)) };
            if get.0 == 0 {
                return Ok(pic);
            }
            if get.0 != DAV1D_EAGAIN {
                return Err(damaged("failed to decode AV1 frame"));
            }
            if !has_data {
                empty_drains += 1;
                if empty_drains >= 3 {
                    return Err(damaged("AV1 bitstream produced no picture"));
                }
            }
        }
        Err(damaged("AV1 bitstream exceeded decode iteration limit"))
    }

    /// Frees the decoder. Pictures that it returned keep their own memory.
    fn close(&mut self) {
        if self.ctx.is_some() {
            // SAFETY: `self.ctx` was created by `dav1d_open` and is closed once here.
            unsafe { dav1d_close(NonNull::new(&mut self.ctx)) };
        }
    }
}

impl Drop for Rav1dDecoder {
    fn drop(&mut self) {
        self.close();
    }
}

struct OwnedData(Dav1dData);

impl Drop for OwnedData {
    fn drop(&mut self) {
        // SAFETY: `self.0` is always a valid `Dav1dData` (empty or from `dav1d_data_create`).
        unsafe { dav1d_data_unref(NonNull::new(&mut self.0)) };
    }
}

struct OwnedPicture(Dav1dPicture);

impl Drop for OwnedPicture {
    fn drop(&mut self) {
        // SAFETY: `self.0` is always a valid `Dav1dPicture` (empty or from `dav1d_get_picture`).
        unsafe { dav1d_picture_unref(NonNull::new(&mut self.0)) };
    }
}

#[derive(Clone, Copy)]
struct SeqColor {
    primaries: u16,
    transfer: u16,
    matrix: u16,
    full_range: bool,
}

enum Planes<'a> {
    Bit8 {
        y: &'a [u8],
        u: &'a [u8],
        v: &'a [u8],
        y_stride: usize,
        uv_stride: usize,
    },
    HighBit {
        bpc: u8,
        y: &'a [u16],
        u: &'a [u16],
        v: &'a [u16],
        y_stride: usize,
        uv_stride: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PixelLayout {
    I400,
    I420,
    I422,
    I444,
}

struct PictureView<'a> {
    width: u32,
    height: u32,
    layout: PixelLayout,
    planes: Planes<'a>,
    seq: SeqColor,
}

impl OwnedPicture {
    fn view(&self) -> Result<PictureView<'_>> {
        let p = &self.0;
        if p.p.w <= 0 || p.p.h <= 0 {
            return Err(FliqError::InvalidDimensions);
        }
        let (width, height) = check_dims(p.p.w as u32, p.p.h as u32)?;
        let layout = match p.p.layout {
            DAV1D_PIXEL_LAYOUT_I400 => PixelLayout::I400,
            DAV1D_PIXEL_LAYOUT_I420 => PixelLayout::I420,
            DAV1D_PIXEL_LAYOUT_I422 => PixelLayout::I422,
            DAV1D_PIXEL_LAYOUT_I444 => PixelLayout::I444,
            _ => return Err(variant("unsupported AV1 pixel layout")),
        };
        let bpc = match p.p.bpc {
            8 | 10 | 12 => p.p.bpc as u8,
            _ => return Err(variant("unsupported AV1 bit depth")),
        };

        let seq = match p.seq_hdr {
            Some(ptr) => {
                // SAFETY: `seq_hdr` is kept alive by `self.0.seq_hdr_ref` while `self` is borrowed.
                let s = unsafe { ptr.as_ref() };
                SeqColor {
                    primaries: s.pri as u16,
                    transfer: s.trc as u16,
                    matrix: s.mtrx as u16,
                    full_range: s.color_range != 0,
                }
            }
            None => SeqColor {
                primaries: 2,
                transfer: 2,
                matrix: 2,
                full_range: true,
            },
        };

        let w = width as usize;
        let h = height as usize;
        let (cw, ch) = match layout {
            PixelLayout::I400 => (0, 0),
            PixelLayout::I420 => (w.div_ceil(2), h.div_ceil(2)),
            PixelLayout::I422 => (w.div_ceil(2), h),
            PixelLayout::I444 => (w, h),
        };

        let y_stride_bytes =
            usize::try_from(p.stride[0]).map_err(|_| damaged("negative or invalid luma stride"))?;
        let y_ptr = p.data[0].ok_or_else(|| damaged("missing luma plane"))?;

        let sample_bytes = if bpc == 8 { 1 } else { 2 };
        if y_stride_bytes < w * sample_bytes || y_stride_bytes % sample_bytes != 0 {
            return Err(damaged("invalid luma stride"));
        }
        let y_stride = y_stride_bytes / sample_bytes;
        let y_len = h
            .checked_mul(y_stride)
            .ok_or_else(|| damaged("luma plane overflow"))?;

        let (uv_stride, uv_len, u_ptr, v_ptr) = if layout == PixelLayout::I400 {
            (0, 0, None, None)
        } else {
            let s = usize::try_from(p.stride[1])
                .map_err(|_| damaged("negative or invalid chroma stride"))?;
            if s < cw * sample_bytes || s % sample_bytes != 0 {
                return Err(damaged("invalid chroma stride"));
            }
            let uv_s = s / sample_bytes;
            let len = ch
                .checked_mul(uv_s)
                .ok_or_else(|| damaged("chroma plane overflow"))?;
            let up = p.data[1].ok_or_else(|| damaged("missing U plane"))?;
            let vp = p.data[2].ok_or_else(|| damaged("missing V plane"))?;
            (uv_s, len, Some(up), Some(vp))
        };

        let planes = if bpc == 8 {
            // SAFETY: `rav1d`'s default allocator allocates `aligned_h * stride` bytes per plane.
            let y = unsafe { slice::from_raw_parts(y_ptr.as_ptr().cast::<u8>(), y_len) };
            let (u, v) = match (u_ptr, v_ptr) {
                (Some(up), Some(vp)) => unsafe {
                    (
                        slice::from_raw_parts(up.as_ptr().cast::<u8>(), uv_len),
                        slice::from_raw_parts(vp.as_ptr().cast::<u8>(), uv_len),
                    )
                },
                _ => (&[][..], &[][..]),
            };
            Planes::Bit8 {
                y,
                u,
                v,
                y_stride,
                uv_stride,
            }
        } else {
            if !(y_ptr.as_ptr() as usize).is_multiple_of(2)
                || u_ptr.is_some_and(|p| !(p.as_ptr() as usize).is_multiple_of(2))
                || v_ptr.is_some_and(|p| !(p.as_ptr() as usize).is_multiple_of(2))
            {
                return Err(damaged("unaligned 16-bit plane buffer"));
            }
            // SAFETY: pointers are 2-byte aligned (64-byte aligned by rav1d) and cover `len` u16s.
            let y = unsafe { slice::from_raw_parts(y_ptr.as_ptr().cast::<u16>(), y_len) };
            let (u, v) = match (u_ptr, v_ptr) {
                (Some(up), Some(vp)) => unsafe {
                    (
                        slice::from_raw_parts(up.as_ptr().cast::<u16>(), uv_len),
                        slice::from_raw_parts(vp.as_ptr().cast::<u16>(), uv_len),
                    )
                },
                _ => (&[][..], &[][..]),
            };
            Planes::HighBit {
                bpc,
                y,
                u,
                v,
                y_stride,
                uv_stride,
            }
        };

        Ok(PictureView {
            width,
            height,
            layout,
            planes,
            seq,
        })
    }
}

// ---------------------------------------------------------------------------
// Item Decoding (av01, grid, iden) for Color and Alpha
// ---------------------------------------------------------------------------

struct DecodedColor {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    cicp: (u16, u16),
}

#[allow(clippy::too_many_arguments)]
fn decode_color_item(
    meta: &Meta,
    meta_bytes: &[u8],
    src: &mut Source<'_>,
    decoder: &mut Rav1dDecoder,
    item_id: u32,
    inherited_nclx: Option<Nclx>,
    channels: usize,
    depth: usize,
) -> Result<DecodedColor> {
    if depth > MAX_DIMG_DEPTH {
        return Err(damaged("derived image reference depth exceeded"));
    }
    let info = meta
        .items
        .get(&item_id)
        .ok_or_else(|| damaged("missing image item in iinf"))?;
    let props = meta.item_props(item_id)?;
    let nclx = inherited_nclx.or(props.nclx);

    match &info.kind {
        b"av01" => {
            let obu = meta.read_item_bytes(meta_bytes, src, item_id)?;
            let pic = decoder.decode_frame(&obu)?;
            drop(obu);
            if channels == 3 {
                // Nothing else to decode. Its buffers are larger than the picture.
                decoder.close();
            }
            let view = pic.view()?;
            let (w, h) = (view.width, view.height);
            let total_bytes = (w as usize)
                .checked_mul(h as usize)
                .and_then(|n| n.checked_mul(channels))
                .ok_or(FliqError::InvalidDimensions)?;
            let mut pixels = vec![0_u8; total_bytes];
            let color = resolve_color(nclx, view.seq)?;
            let dst = DstRect {
                row_stride: w as usize * channels,
                x: 0,
                y: 0,
                w: w as usize,
                h: h as usize,
                channels,
            };
            write_rgb(&view, &color, &mut pixels, dst)?;
            Ok(DecodedColor {
                pixels,
                width: w,
                height: h,
                cicp: (color.primaries, color.transfer),
            })
        }
        b"grid" => {
            let desc_bytes = meta.read_item_bytes(meta_bytes, src, item_id)?;
            let grid = parse_grid(&desc_bytes)?;
            if let Some((iw, ih)) = props.ispe {
                if iw != grid.width || ih != grid.height {
                    return Err(damaged("grid ispe does not match grid dimensions"));
                }
            }
            let tiles = meta
                .dimg
                .get(&item_id)
                .ok_or_else(|| damaged("grid item missing dimg references"))?;
            let expected = (grid.rows as usize)
                .checked_mul(grid.cols as usize)
                .ok_or_else(|| damaged("grid tile count overflow"))?;
            if tiles.len() != expected {
                return Err(damaged("grid tile count mismatch"));
            }

            let total_bytes = (grid.width as usize)
                .checked_mul(grid.height as usize)
                .and_then(|n| n.checked_mul(channels))
                .ok_or(FliqError::InvalidDimensions)?;
            let mut pixels = vec![0_u8; total_bytes];
            let row_stride = grid.width as usize * channels;
            let mut tile_dims: Option<(u32, u32)> = None;
            let mut cicp = (2_u16, 2_u16);

            for (idx, &tile_id) in tiles.iter().enumerate() {
                let tile_info = meta
                    .items
                    .get(&tile_id)
                    .ok_or_else(|| damaged("grid tile missing from iinf"))?;
                if tile_info.kind != *b"av01" {
                    return Err(variant("unsupported grid tile codec"));
                }
                let tile_props = meta.item_props(tile_id)?;
                let tile_nclx = nclx.or(tile_props.nclx);
                let obu = meta.read_item_bytes(meta_bytes, src, tile_id)?;
                let pic = decoder.decode_frame(&obu)?;
                let view = pic.view()?;

                let (tw, th) = match tile_dims {
                    None => {
                        validate_grid_tiles(
                            grid.rows,
                            grid.cols,
                            grid.width,
                            grid.height,
                            view.width,
                            view.height,
                        )?;
                        tile_dims = Some((view.width, view.height));
                        (view.width, view.height)
                    }
                    Some(dims) => {
                        if dims != (view.width, view.height) {
                            return Err(damaged("inconsistent grid tile dimensions"));
                        }
                        dims
                    }
                };

                let color = resolve_color(tile_nclx, view.seq)?;
                if idx == 0 {
                    cicp = (color.primaries, color.transfer);
                }

                let r = (idx as u32) / grid.cols;
                let c = (idx as u32) % grid.cols;
                let dst_x = c * tw;
                let dst_y = r * th;
                let copy_w = tw.min(grid.width - dst_x) as usize;
                let copy_h = th.min(grid.height - dst_y) as usize;

                let dst = DstRect {
                    row_stride,
                    x: dst_x as usize,
                    y: dst_y as usize,
                    w: copy_w,
                    h: copy_h,
                    channels,
                };
                write_rgb(&view, &color, &mut pixels, dst)?;
            }

            Ok(DecodedColor {
                pixels,
                width: grid.width,
                height: grid.height,
                cicp,
            })
        }
        b"iden" => {
            let targets = meta
                .dimg
                .get(&item_id)
                .ok_or_else(|| damaged("iden item missing dimg reference"))?;
            let &target_id = targets
                .first()
                .ok_or_else(|| damaged("iden item has empty dimg reference"))?;
            decode_color_item(
                meta,
                meta_bytes,
                src,
                decoder,
                target_id,
                nclx,
                channels,
                depth + 1,
            )
        }
        _ => Err(variant("unsupported AVIF primary item type")),
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_alpha_item(
    meta: &Meta,
    meta_bytes: &[u8],
    src: &mut Source<'_>,
    decoder: &mut Rav1dDecoder,
    item_id: u32,
    inherited_nclx: Option<Nclx>,
    rgba: &mut [u8],
    expected_w: u32,
    expected_h: u32,
    depth: usize,
) -> Result<()> {
    if depth > MAX_DIMG_DEPTH {
        return Err(damaged("alpha derived reference depth exceeded"));
    }
    let info = meta
        .items
        .get(&item_id)
        .ok_or_else(|| damaged("missing alpha item in iinf"))?;
    let props = meta.item_props(item_id)?;
    let nclx = inherited_nclx.or(props.nclx);
    let row_stride = expected_w as usize * 4;

    match &info.kind {
        b"av01" => {
            let obu = meta.read_item_bytes(meta_bytes, src, item_id)?;
            let pic = decoder.decode_frame(&obu)?;
            let view = pic.view()?;
            if view.width != expected_w || view.height != expected_h {
                return Err(damaged("alpha dimensions do not match image"));
            }
            let full_range = nclx.map_or(view.seq.full_range, |n| n.full_range);
            let dst = DstRect {
                row_stride,
                x: 0,
                y: 0,
                w: expected_w as usize,
                h: expected_h as usize,
                channels: 4,
            };
            write_alpha(&view, full_range, rgba, dst);
            Ok(())
        }
        b"grid" => {
            let desc_bytes = meta.read_item_bytes(meta_bytes, src, item_id)?;
            let grid = parse_grid(&desc_bytes)?;
            if grid.width != expected_w || grid.height != expected_h {
                return Err(damaged("alpha grid dimensions do not match image"));
            }
            let tiles = meta
                .dimg
                .get(&item_id)
                .ok_or_else(|| damaged("alpha grid missing dimg references"))?;
            let expected = (grid.rows as usize)
                .checked_mul(grid.cols as usize)
                .ok_or_else(|| damaged("alpha grid tile overflow"))?;
            if tiles.len() != expected {
                return Err(damaged("alpha grid tile count mismatch"));
            }
            let mut tile_dims: Option<(u32, u32)> = None;
            for (idx, &tile_id) in tiles.iter().enumerate() {
                let tile_info = meta
                    .items
                    .get(&tile_id)
                    .ok_or_else(|| damaged("alpha tile missing from iinf"))?;
                if tile_info.kind != *b"av01" {
                    return Err(variant("unsupported alpha grid tile codec"));
                }
                let tile_props = meta.item_props(tile_id)?;
                let tile_nclx = nclx.or(tile_props.nclx);
                let obu = meta.read_item_bytes(meta_bytes, src, tile_id)?;
                let pic = decoder.decode_frame(&obu)?;
                let view = pic.view()?;

                let (tw, th) = match tile_dims {
                    None => {
                        validate_grid_tiles(
                            grid.rows,
                            grid.cols,
                            grid.width,
                            grid.height,
                            view.width,
                            view.height,
                        )?;
                        tile_dims = Some((view.width, view.height));
                        (view.width, view.height)
                    }
                    Some(dims) => {
                        if dims != (view.width, view.height) {
                            return Err(damaged("inconsistent alpha grid tile dimensions"));
                        }
                        dims
                    }
                };
                let full_range = tile_nclx.map_or(view.seq.full_range, |n| n.full_range);
                let r = (idx as u32) / grid.cols;
                let c = (idx as u32) % grid.cols;
                let dst_x = c * tw;
                let dst_y = r * th;
                let copy_w = tw.min(grid.width - dst_x) as usize;
                let copy_h = th.min(grid.height - dst_y) as usize;
                let dst = DstRect {
                    row_stride,
                    x: dst_x as usize,
                    y: dst_y as usize,
                    w: copy_w,
                    h: copy_h,
                    channels: 4,
                };
                write_alpha(&view, full_range, rgba, dst);
            }
            Ok(())
        }
        b"iden" => {
            let targets = meta
                .dimg
                .get(&item_id)
                .ok_or_else(|| damaged("alpha iden missing dimg reference"))?;
            let &target_id = targets
                .first()
                .ok_or_else(|| damaged("alpha iden has empty dimg reference"))?;
            decode_alpha_item(
                meta,
                meta_bytes,
                src,
                decoder,
                target_id,
                nclx,
                rgba,
                expected_w,
                expected_h,
                depth + 1,
            )
        }
        _ => Err(variant("unsupported AVIF alpha item type")),
    }
}

fn validate_grid_tiles(
    rows: u32,
    cols: u32,
    out_w: u32,
    out_h: u32,
    tile_w: u32,
    tile_h: u32,
) -> Result<()> {
    let total_w = u64::from(cols) * u64::from(tile_w);
    let total_h = u64::from(rows) * u64::from(tile_h);
    let prev_w = u64::from(cols - 1) * u64::from(tile_w);
    let prev_h = u64::from(rows - 1) * u64::from(tile_h);
    if total_w < u64::from(out_w)
        || total_h < u64::from(out_h)
        || prev_w >= u64::from(out_w)
        || prev_h >= u64::from(out_h)
    {
        return Err(damaged("grid tile dimensions do not match output size"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Color Conversion (8/10/12-bit, 4:2:0 / 4:2:2 / 4:4:4 / Mono, Full & Limited)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Matrix {
    Identity,
    Bt709,
    Bt601,
    Fcc,
    Smpte240,
    Bt2020Ncl,
}

struct ResolvedColor {
    matrix: Matrix,
    full_range: bool,
    primaries: u16,
    transfer: u16,
}

fn resolve_color(nclx: Option<Nclx>, seq: SeqColor) -> Result<ResolvedColor> {
    let (primaries, transfer, matrix_code, full_range) = match nclx {
        Some(n) => (
            if n.primaries != 2 {
                n.primaries
            } else {
                seq.primaries
            },
            if n.transfer != 2 {
                n.transfer
            } else {
                seq.transfer
            },
            if n.matrix != 2 { n.matrix } else { seq.matrix },
            n.full_range,
        ),
        None => (seq.primaries, seq.transfer, seq.matrix, seq.full_range),
    };
    let matrix = match matrix_code {
        0 => Matrix::Identity,
        1 => Matrix::Bt709,
        2 | 5 | 6 => Matrix::Bt601,
        4 => Matrix::Fcc,
        7 => Matrix::Smpte240,
        9 => Matrix::Bt2020Ncl,
        _ => return Err(variant("unsupported AVIF color matrix")),
    };
    Ok(ResolvedColor {
        matrix,
        full_range,
        primaries,
        transfer,
    })
}

#[derive(Clone, Copy)]
struct YuvCoeffs {
    y_offset: i32,
    bias: i32,
    cy: i32,
    crv: i32,
    cgu: i32,
    cgv: i32,
    cbu: i32,
}

impl YuvCoeffs {
    fn new(matrix: Matrix, full_range: bool, bpc: u8) -> Self {
        let (kr, kb) = match matrix {
            Matrix::Bt709 => (0.2126_f64, 0.0722_f64),
            Matrix::Bt601 | Matrix::Identity => (0.299_f64, 0.114_f64),
            Matrix::Fcc => (0.30_f64, 0.11_f64),
            Matrix::Smpte240 => (0.212_f64, 0.087_f64),
            Matrix::Bt2020Ncl => (0.2627_f64, 0.0593_f64),
        };
        let kg = 1.0 - kr - kb;
        let shift = bpc - 8;
        let max_val = ((1_u32 << bpc) - 1) as f64;
        let bias = 1_i32 << (bpc - 1);
        let (y_offset, scale_y, scale_c) = if full_range {
            (0_i32, 255.0 / max_val, 255.0 / max_val)
        } else {
            let y_min = 16_i32 << shift;
            let y_span = (219_u32 << shift) as f64;
            let c_span = (224_u32 << shift) as f64;
            (y_min, 255.0 / y_span, 255.0 / c_span)
        };
        const Q: f64 = 16384.0;
        Self {
            y_offset,
            bias,
            cy: (scale_y * Q).round() as i32,
            crv: (scale_c * 2.0 * (1.0 - kr) * Q).round() as i32,
            cgu: (scale_c * (2.0 * kb * (1.0 - kb) / kg) * Q).round() as i32,
            cgv: (scale_c * (2.0 * kr * (1.0 - kr) / kg) * Q).round() as i32,
            cbu: (scale_c * 2.0 * (1.0 - kb) * Q).round() as i32,
        }
    }

    #[inline(always)]
    fn rgb(&self, y: i32, u: i32, v: i32) -> [u8; 3] {
        let yy = (y - self.y_offset) * self.cy + (1 << 13);
        let uu = u - self.bias;
        let vv = v - self.bias;
        let r = ((yy + self.crv * vv) >> 14).clamp(0, 255) as u8;
        let g = ((yy - self.cgu * uu - self.cgv * vv) >> 14).clamp(0, 255) as u8;
        let b = ((yy + self.cbu * uu) >> 14).clamp(0, 255) as u8;
        [r, g, b]
    }
}

fn build_luma_lut(bpc: u8, full_range: bool) -> Vec<u8> {
    let entries = 1_usize << bpc;
    let max_val = (entries - 1) as f64;
    let shift = bpc - 8;
    let y_min = (16_u32 << shift) as f64;
    let y_span = (219_u32 << shift) as f64;
    (0..entries)
        .map(|i| {
            let v = if full_range {
                (i as f64) * 255.0 / max_val
            } else {
                ((i as f64) - y_min) * 255.0 / y_span
            };
            v.round().clamp(0.0, 255.0) as u8
        })
        .collect()
}

trait Sample: Copy + Sync {
    fn to_i32(self) -> i32;
    fn to_idx(self, mask: usize) -> usize;
}

impl Sample for u8 {
    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn to_idx(self, _mask: usize) -> usize {
        usize::from(self)
    }
}

impl Sample for u16 {
    #[inline(always)]
    fn to_i32(self) -> i32 {
        i32::from(self)
    }

    #[inline(always)]
    fn to_idx(self, mask: usize) -> usize {
        usize::from(self).min(mask)
    }
}

#[derive(Clone, Copy)]
struct DstRect {
    row_stride: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    channels: usize,
}

fn write_rgb(
    view: &PictureView<'_>,
    color: &ResolvedColor,
    dst: &mut [u8],
    rect: DstRect,
) -> Result<()> {
    if view.layout != PixelLayout::I400
        && color.matrix == Matrix::Identity
        && view.layout != PixelLayout::I444
    {
        return Err(variant("identity color matrix requires 4:4:4 sampling"));
    }

    match &view.planes {
        Planes::Bit8 {
            y,
            u,
            v,
            y_stride,
            uv_stride,
        } => write_rgb_typed(
            8,
            view.width as usize,
            view.height as usize,
            view.layout,
            color,
            y,
            u,
            v,
            *y_stride,
            *uv_stride,
            dst,
            rect,
        ),
        Planes::HighBit {
            bpc,
            y,
            u,
            v,
            y_stride,
            uv_stride,
        } => write_rgb_typed(
            *bpc,
            view.width as usize,
            view.height as usize,
            view.layout,
            color,
            y,
            u,
            v,
            *y_stride,
            *uv_stride,
            dst,
            rect,
        ),
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_rgb_typed<S: Sample>(
    bpc: u8,
    src_w: usize,
    src_h: usize,
    layout: PixelLayout,
    color: &ResolvedColor,
    y_plane: &[S],
    u_plane: &[S],
    v_plane: &[S],
    y_stride: usize,
    uv_stride: usize,
    dst: &mut [u8],
    rect: DstRect,
) {
    let start_byte = rect.y * rect.row_stride;
    let end_byte = (rect.y + rect.h) * rect.row_stride;
    let target_rows = &mut dst[start_byte..end_byte];
    let parallel = rect.w * rect.h >= PARALLEL_THRESHOLD;

    match layout {
        PixelLayout::I400 => {
            let lut = build_luma_lut(bpc, color.full_range);
            let mask = (1_usize << bpc) - 1;
            let row_fn = |(row_idx, out_row): (usize, &mut [u8])| {
                let y_row = &y_plane[row_idx * y_stride..row_idx * y_stride + rect.w];
                let out = &mut out_row[rect.x * rect.channels..(rect.x + rect.w) * rect.channels];
                if rect.channels == 3 {
                    for (&ys, px) in y_row.iter().zip(out.as_chunks_mut::<3>().0) {
                        let g = lut[ys.to_idx(mask)];
                        px[0] = g;
                        px[1] = g;
                        px[2] = g;
                    }
                } else {
                    for (&ys, px) in y_row.iter().zip(out.as_chunks_mut::<4>().0) {
                        let g = lut[ys.to_idx(mask)];
                        px[0] = g;
                        px[1] = g;
                        px[2] = g;
                        px[3] = 255;
                    }
                }
            };
            if parallel {
                target_rows
                    .par_chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            } else {
                target_rows
                    .chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            }
        }
        PixelLayout::I444 if color.matrix == Matrix::Identity => {
            // ITU-T H.273 Identity stores planes in G, B, R order.
            let lut = build_luma_lut(bpc, color.full_range);
            let mask = (1_usize << bpc) - 1;
            let row_fn = |(row_idx, out_row): (usize, &mut [u8])| {
                let g_row = &y_plane[row_idx * y_stride..row_idx * y_stride + rect.w];
                let b_row = &u_plane[row_idx * uv_stride..row_idx * uv_stride + rect.w];
                let r_row = &v_plane[row_idx * uv_stride..row_idx * uv_stride + rect.w];
                let out = &mut out_row[rect.x * rect.channels..(rect.x + rect.w) * rect.channels];
                for x in 0..rect.w {
                    let o = x * rect.channels;
                    out[o] = lut[r_row[x].to_idx(mask)];
                    out[o + 1] = lut[g_row[x].to_idx(mask)];
                    out[o + 2] = lut[b_row[x].to_idx(mask)];
                    if rect.channels == 4 {
                        out[o + 3] = 255;
                    }
                }
            };
            if parallel {
                target_rows
                    .par_chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            } else {
                target_rows
                    .chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            }
        }
        PixelLayout::I444 => {
            let c = YuvCoeffs::new(color.matrix, color.full_range, bpc);
            let row_fn = |(row_idx, out_row): (usize, &mut [u8])| {
                let y_row = &y_plane[row_idx * y_stride..row_idx * y_stride + rect.w];
                let u_row = &u_plane[row_idx * uv_stride..row_idx * uv_stride + rect.w];
                let v_row = &v_plane[row_idx * uv_stride..row_idx * uv_stride + rect.w];
                let out = &mut out_row[rect.x * rect.channels..(rect.x + rect.w) * rect.channels];
                for x in 0..rect.w {
                    let rgb = c.rgb(y_row[x].to_i32(), u_row[x].to_i32(), v_row[x].to_i32());
                    let o = x * rect.channels;
                    out[o..o + 3].copy_from_slice(&rgb);
                    if rect.channels == 4 {
                        out[o + 3] = 255;
                    }
                }
            };
            if parallel {
                target_rows
                    .par_chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            } else {
                target_rows
                    .chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            }
        }
        PixelLayout::I422 => {
            let c = YuvCoeffs::new(color.matrix, color.full_range, bpc);
            let cw = src_w.div_ceil(2);
            let row_fn = |(row_idx, out_row): (usize, &mut [u8])| {
                let y_row = &y_plane[row_idx * y_stride..row_idx * y_stride + rect.w];
                let u_row = &u_plane[row_idx * uv_stride..row_idx * uv_stride + cw];
                let v_row = &v_plane[row_idx * uv_stride..row_idx * uv_stride + cw];
                let out = &mut out_row[rect.x * rect.channels..(rect.x + rect.w) * rect.channels];
                convert_row_422(&c, y_row, u_row, v_row, out, rect.w, rect.channels);
            };
            if parallel {
                target_rows
                    .par_chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            } else {
                target_rows
                    .chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            }
        }
        PixelLayout::I420 => {
            let c = YuvCoeffs::new(color.matrix, color.full_range, bpc);
            let cw = src_w.div_ceil(2);
            let ch = src_h.div_ceil(2);
            let row_fn = |(row_idx, out_row): (usize, &mut [u8])| {
                let y_row = &y_plane[row_idx * y_stride..row_idx * y_stride + rect.w];
                let cy0 = row_idx >> 1;
                let cy1 = if (row_idx & 1) == 0 {
                    cy0.saturating_sub(1)
                } else {
                    (cy0 + 1).min(ch - 1)
                };
                let u0 = &u_plane[cy0 * uv_stride..cy0 * uv_stride + cw];
                let u1 = &u_plane[cy1 * uv_stride..cy1 * uv_stride + cw];
                let v0 = &v_plane[cy0 * uv_stride..cy0 * uv_stride + cw];
                let v1 = &v_plane[cy1 * uv_stride..cy1 * uv_stride + cw];
                let out = &mut out_row[rect.x * rect.channels..(rect.x + rect.w) * rect.channels];
                convert_row_420(&c, y_row, u0, u1, v0, v1, out, rect.w, rect.channels);
            };
            if parallel {
                target_rows
                    .par_chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            } else {
                target_rows
                    .chunks_exact_mut(rect.row_stride)
                    .enumerate()
                    .for_each(row_fn);
            }
        }
    }
}

#[inline]
fn convert_row_422<S: Sample>(
    c: &YuvCoeffs,
    y_row: &[S],
    u_row: &[S],
    v_row: &[S],
    out: &mut [u8],
    w: usize,
    channels: usize,
) {
    let cw = u_row.len();
    for (x, &ys) in y_row.iter().enumerate().take(w) {
        let cx = x >> 1;
        let cx_adj = if (x & 1) == 0 {
            cx.saturating_sub(1)
        } else {
            (cx + 1).min(cw - 1)
        };
        let u = (3 * u_row[cx].to_i32() + u_row[cx_adj].to_i32() + 2) >> 2;
        let v = (3 * v_row[cx].to_i32() + v_row[cx_adj].to_i32() + 2) >> 2;
        let rgb = c.rgb(ys.to_i32(), u, v);
        let o = x * channels;
        out[o..o + 3].copy_from_slice(&rgb);
        if channels == 4 {
            out[o + 3] = 255;
        }
    }
}

/// 2D 9:3:3:1 bilinear chroma upsampling matching libavif/libyuv, with a
/// sliding window over interior chroma pairs to minimize loads and bounds checks.
#[allow(clippy::too_many_arguments)]
#[inline]
fn convert_row_420<S: Sample>(
    c: &YuvCoeffs,
    y_row: &[S],
    u0: &[S],
    u1: &[S],
    v0: &[S],
    v1: &[S],
    out: &mut [u8],
    w: usize,
    channels: usize,
) {
    let cw = u0.len();
    let pairs = w / 2;

    if pairs == 0 {
        let u = (3 * u0[0].to_i32() + u1[0].to_i32() + 2) >> 2;
        let v = (3 * v0[0].to_i32() + v1[0].to_i32() + 2) >> 2;
        let rgb = c.rgb(y_row[0].to_i32(), u, v);
        out[..3].copy_from_slice(&rgb);
        if channels == 4 {
            out[3] = 255;
        }
        return;
    }

    let mut u_prev = 3 * u0[0].to_i32() + u1[0].to_i32();
    let mut v_prev = 3 * v0[0].to_i32() + v1[0].to_i32();
    let mut u_cur = u_prev;
    let mut v_cur = v_prev;

    let mut x = 0_usize;
    for cx in 0..pairs {
        let next_idx = (cx + 1).min(cw - 1);
        let u_next = 3 * u0[next_idx].to_i32() + u1[next_idx].to_i32();
        let v_next = 3 * v0[next_idx].to_i32() + v1[next_idx].to_i32();

        let u_even = (3 * u_cur + u_prev + 8) >> 4;
        let v_even = (3 * v_cur + v_prev + 8) >> 4;
        let u_odd = (3 * u_cur + u_next + 8) >> 4;
        let v_odd = (3 * v_cur + v_next + 8) >> 4;

        let rgb0 = c.rgb(y_row[x].to_i32(), u_even, v_even);
        let rgb1 = c.rgb(y_row[x + 1].to_i32(), u_odd, v_odd);
        let o0 = x * channels;
        let o1 = o0 + channels;
        out[o0..o0 + 3].copy_from_slice(&rgb0);
        out[o1..o1 + 3].copy_from_slice(&rgb1);
        if channels == 4 {
            out[o0 + 3] = 255;
            out[o1 + 3] = 255;
        }

        u_prev = u_cur;
        v_prev = v_cur;
        u_cur = u_next;
        v_cur = v_next;
        x += 2;
    }

    if x < w {
        let u_even = (3 * u_cur + u_prev + 8) >> 4;
        let v_even = (3 * v_cur + v_prev + 8) >> 4;
        let rgb = c.rgb(y_row[x].to_i32(), u_even, v_even);
        let o = x * channels;
        out[o..o + 3].copy_from_slice(&rgb);
        if channels == 4 {
            out[o + 3] = 255;
        }
    }
}

fn write_alpha(view: &PictureView<'_>, full_range: bool, rgba: &mut [u8], rect: DstRect) {
    match &view.planes {
        Planes::Bit8 { y, y_stride, .. } => {
            write_alpha_typed(8, full_range, y, *y_stride, rgba, rect);
        }
        Planes::HighBit {
            bpc, y, y_stride, ..
        } => {
            write_alpha_typed(*bpc, full_range, y, *y_stride, rgba, rect);
        }
    }
}

fn write_alpha_typed<S: Sample>(
    bpc: u8,
    full_range: bool,
    plane: &[S],
    stride: usize,
    rgba: &mut [u8],
    rect: DstRect,
) {
    let lut = build_luma_lut(bpc, full_range);
    let mask = (1_usize << bpc) - 1;
    let start_byte = rect.y * rect.row_stride;
    let end_byte = (rect.y + rect.h) * rect.row_stride;
    for (row_idx, out_row) in rgba[start_byte..end_byte]
        .chunks_exact_mut(rect.row_stride)
        .enumerate()
    {
        let a_row = &plane[row_idx * stride..row_idx * stride + rect.w];
        let out = &mut out_row[rect.x * 4..(rect.x + rect.w) * 4];
        for (&s, px) in a_row.iter().zip(out.as_chunks_mut::<4>().0) {
            px[3] = lut[s.to_idx(mask)];
        }
    }
}

fn unpremultiply_rgba(pixels: &mut [u8]) {
    let unpremult = |px: &mut [u8]| {
        let a = u32::from(px[3]);
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    };
    if pixels.len() >= PARALLEL_THRESHOLD * 4 {
        pixels.par_chunks_exact_mut(4).for_each(unpremult);
    } else {
        for px in pixels.as_chunks_mut::<4>().0 {
            unpremult(px);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("avif")
            .join(name)
    }

    fn decode_slice(bytes: &[u8]) -> Result<Decoded> {
        let mut src = Source::Slice(bytes);
        decode_from_source(&mut src)
    }

    fn dims_slice(bytes: &[u8]) -> Result<(u32, u32)> {
        let mut src = Source::Slice(bytes);
        dimensions_from_source(&mut src)
    }

    fn mean_abs_diff(actual: &[u8], expected: &[u8], channels: usize) -> Vec<f64> {
        assert_eq!(actual.len(), expected.len());
        let count = (actual.len() / channels) as f64;
        let mut sums = vec![0_u64; channels];
        for (a, b) in actual
            .chunks_exact(channels)
            .zip(expected.chunks_exact(channels))
        {
            for c in 0..channels {
                sums[c] += u64::from(a[c].abs_diff(b[c]));
            }
        }
        sums.into_iter().map(|s| s as f64 / count).collect()
    }

    fn assert_matches_pillow(stem: &str, expect_alpha: bool) {
        let avif_path = fixture(&format!("{stem}.avif"));
        let png_path = fixture(&format!("{stem}.png"));

        let expected = image::open(&png_path).unwrap();
        let (exp_w, exp_h) = (expected.width(), expected.height());

        assert_eq!(
            dimensions(&avif_path),
            Some((exp_w, exp_h)),
            "{stem}: container dimensions mismatch"
        );

        let (actual, _icc) = decode(&avif_path).unwrap();
        assert_eq!(
            (actual.width(), actual.height()),
            (exp_w, exp_h),
            "{stem}: decoded dimensions mismatch"
        );
        assert_eq!(
            actual.color().has_alpha(),
            expect_alpha,
            "{stem}: alpha mismatch"
        );

        let (act_bytes, exp_bytes, ch) = if expect_alpha {
            (
                actual.into_rgba8().into_raw(),
                expected.into_rgba8().into_raw(),
                4,
            )
        } else {
            (
                actual.into_rgb8().into_raw(),
                expected.into_rgb8().into_raw(),
                3,
            )
        };
        let mads = mean_abs_diff(&act_bytes, &exp_bytes, ch);
        for (c, mad) in mads.iter().enumerate() {
            assert!(
                *mad < 2.0,
                "{stem}: channel {c} MAD {mad:.3} exceeded 2.0 (all: {mads:?})"
            );
        }
    }

    #[test]
    fn pillow_fixtures_match_reference_pixels() {
        assert_matches_pillow("rgb_420", false);
        assert_matches_pillow("rgb_422", false);
        assert_matches_pillow("rgb_444", false);
        assert_matches_pillow("limited_range", false);
        assert_matches_pillow("monochrome", false);
        assert_matches_pillow("rgba_alpha", true);
        assert_matches_pillow("rgba_prem", true);
        assert_matches_pillow("irot90", false);
        assert_matches_pillow("irot_imir", false);
        assert_matches_pillow("avis_sequence", false);
        assert_matches_pillow("grid_2x2", false);
    }

    #[test]
    fn display_p3_nclx_synthesizes_moxcms_profile() {
        let path = fixture("display_p3.avif");
        assert_eq!(dimensions(&path), Some((32, 24)));
        let (img, profile) = decode(&path).unwrap();
        assert_eq!((img.width(), img.height()), (32, 24));
        let icc_bytes = profile.expect("Display P3 profile should be returned");
        let parsed = ColorProfile::new_from_slice(&icc_bytes).unwrap();
        let ref_p3 = ColorProfile::new_display_p3();
        for (a, b) in parsed
            .colorant_matrix()
            .v
            .iter()
            .flatten()
            .zip(ref_p3.colorant_matrix().v.iter().flatten())
        {
            assert!((a - b).abs() < 0.001);
        }
    }

    #[test]
    fn embedded_icc_profile_is_returned_and_srgb_is_dropped() {
        // Patch the colr box in rgb_444.avif to carry a real Display P3 prof ICC.
        let p3_icc = ColorProfile::new_display_p3().encode().unwrap();
        let srgb_icc = ColorProfile::new_srgb().encode().unwrap();
        let base = std::fs::read(fixture("display_p3.avif")).unwrap();

        let with_prof = |icc_data: &[u8]| -> Vec<u8> {
            // Replace the 19-byte colr(nclx) box inside ipco, adjusting ancestor box sizes.
            let needle = b"\x00\x00\x00\x13colrnclx\x00\x0c\x00\x0d\x00\x06\x80";
            let pos = base
                .windows(needle.len())
                .position(|w| w == needle)
                .expect("colr nclx box");
            let new_colr_len = 8 + 4 + icc_data.len();
            let delta = (new_colr_len - needle.len()) as u32;

            let mut out = Vec::with_capacity(base.len() + delta as usize);
            out.extend_from_slice(&base[..pos]);
            out.extend_from_slice(&(new_colr_len as u32).to_be_bytes());
            out.extend_from_slice(b"colrprof");
            out.extend_from_slice(icc_data);
            out.extend_from_slice(&base[pos + needle.len()..]);

            // Update sizes of meta, iprp, ipco and the mdat offset in iloc.
            for tag in [b"meta", b"iprp", b"ipco"] {
                let p = out.windows(4).position(|w| w == tag).unwrap() - 4;
                let sz = u32::from_be_bytes(out[p..p + 4].try_into().unwrap()) + delta;
                out[p..p + 4].copy_from_slice(&sz.to_be_bytes());
            }
            // Update iloc v0 single-item 4-byte file offset (last 8 bytes of iloc: offset, len).
            let iloc_pos = out.windows(4).position(|w| w == b"iloc").unwrap() - 4;
            let iloc_sz =
                u32::from_be_bytes(out[iloc_pos..iloc_pos + 4].try_into().unwrap()) as usize;
            let off_pos = iloc_pos + iloc_sz - 8;
            let old_off = u32::from_be_bytes(out[off_pos..off_pos + 4].try_into().unwrap());
            out[off_pos..off_pos + 4].copy_from_slice(&(old_off + delta).to_be_bytes());
            out
        };

        let (_, prof) = decode_slice(&with_prof(&p3_icc)).unwrap();
        assert_eq!(prof.as_deref(), Some(p3_icc.as_slice()));

        let (_, srgb_prof) = decode_slice(&with_prof(&srgb_icc)).unwrap();
        assert!(srgb_prof.is_none());
    }

    #[test]
    fn high_bitdepth_yuv_and_identity_math() {
        // Verify 10-bit and 12-bit YUV (BT.709, BT.2020 NCL) and GBR Identity conversion.
        let c10 = YuvCoeffs::new(Matrix::Bt709, false, 10);
        assert_eq!(c10.rgb(64, 512, 512), [0, 0, 0]);
        assert_eq!(c10.rgb(940, 512, 512), [255, 255, 255]);

        let c12 = YuvCoeffs::new(Matrix::Bt2020Ncl, true, 12);
        assert_eq!(c12.rgb(0, 2048, 2048), [0, 0, 0]);
        assert_eq!(c12.rgb(4095, 2048, 2048), [255, 255, 255]);

        let g = [2048_u16, 4095];
        let b = [1024_u16, 0];
        let r = [4095_u16, 2048];
        let view = PictureView {
            width: 2,
            height: 1,
            layout: PixelLayout::I444,
            planes: Planes::HighBit {
                bpc: 12,
                y: &g,
                u: &b,
                v: &r,
                y_stride: 2,
                uv_stride: 2,
            },
            seq: SeqColor {
                primaries: 1,
                transfer: 13,
                matrix: 0,
                full_range: true,
            },
        };
        let color = resolve_color(None, view.seq).unwrap();
        let mut out = vec![0_u8; 6];
        write_rgb(
            &view,
            &color,
            &mut out,
            DstRect {
                row_stride: 6,
                x: 0,
                y: 0,
                w: 2,
                h: 1,
                channels: 3,
            },
        )
        .unwrap();
        assert_eq!(out, [255, 128, 64, 128, 255, 0]);
    }

    #[test]
    fn error_codes_for_invalid_variant_and_oversized() {
        // Non-AVIF container (HEIC) -> ImageVariant.
        let mut heic = vec![0, 0, 0, 0x18];
        heic.extend_from_slice(b"ftypheic\x00\x00\x00\x00mif1heic");
        assert_eq!(decode_slice(&heic).unwrap_err().code(), Code::ImageVariant);

        // Damaged garbage -> ImageDamaged.
        assert_eq!(
            decode_slice(b"not an avif file at all").unwrap_err().code(),
            Code::ImageDamaged
        );
        assert_eq!(decode_slice(b"").unwrap_err().code(), Code::ImageDamaged);

        // Oversized ispe (> 128_000_000 pixels) -> InvalidDimensions.
        let mut huge = std::fs::read(fixture("monochrome.avif")).unwrap();
        let ispe = huge.windows(4).position(|w| w == b"ispe").unwrap();
        huge[ispe + 8..ispe + 12].copy_from_slice(&20_000_u32.to_be_bytes());
        huge[ispe + 12..ispe + 16].copy_from_slice(&20_000_u32.to_be_bytes());
        assert!(matches!(
            decode_slice(&huge),
            Err(FliqError::InvalidDimensions)
        ));
        assert!(dims_slice(&huge).is_err());
    }

    #[test]
    fn truncated_and_bit_flipped_files_never_panic() {
        let data = std::fs::read(fixture("rgba_alpha.avif")).unwrap();
        // Every truncation point from 0 to len - 1.
        for cut in 0..data.len() {
            let slice = &data[..cut];
            let _ = dims_slice(slice);
            let _ = decode_slice(slice);
        }
        // Single-bit flips spread across header, meta, and AV1 payload.
        let mut flipped = data.clone();
        let step = (data.len() / 160).max(1);
        for i in (0..data.len()).step_by(step) {
            for bit in [0_u8, 3, 7] {
                flipped[i] ^= 1 << bit;
                let _ = dims_slice(&flipped);
                let _ = decode_slice(&flipped);
                flipped[i] ^= 1 << bit;
            }
        }
    }

    #[test]
    fn all_eight_irot_imir_orientations_match_exif() {
        use image::metadata::Orientation;
        // Standard MIAF/libavif irot/imir sequences for EXIF orientations 1..=8.
        type Steps = &'static [Option<u8>];
        let cases: &[(u8, Steps, Steps)] = &[
            (1, &[], &[]),
            (2, &[], &[Some(1)]),
            (3, &[Some(2)], &[]),
            (4, &[], &[Some(0)]),
            (5, &[Some(1)], &[Some(0)]),
            (6, &[Some(3)], &[]),
            (7, &[Some(3)], &[Some(0)]),
            (8, &[Some(1)], &[]),
        ];
        let (w, h) = (11_u32, 7_u32);
        let src = RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x * 20) as u8, (y * 30) as u8, 77])
        });
        for &(exif, rots, mirs) in cases {
            let mut tf = Transform::default();
            for r in rots.iter().flatten() {
                tf.apply_irot(*r);
            }
            for m in mirs.iter().flatten() {
                tf.apply_imir(*m);
            }
            let (raw, ow, oh) = tf.apply(src.as_raw().clone(), w, h, 3);
            let actual = RgbImage::from_raw(ow, oh, raw).unwrap();

            let mut expected = DynamicImage::ImageRgb8(src.clone());
            expected.apply_orientation(Orientation::from_exif(exif).unwrap());
            let expected = expected.into_rgb8();

            assert_eq!(actual.dimensions(), expected.dimensions(), "exif {exif}");
            assert_eq!(
                tf.swaps_dimensions(),
                actual.width() != w,
                "exif {exif} swap"
            );
            assert_eq!(actual.as_raw(), expected.as_raw(), "exif {exif}");
        }
    }

    #[test]
    fn nclx_overrides_sequence_header_and_pq_hlg_decode_normally() {
        let base = std::fs::read(fixture("display_p3.avif")).unwrap();
        let needle = b"colrnclx\x00\x0c\x00\x0d\x00\x06\x80";
        let pos = base
            .windows(needle.len())
            .position(|w| w == needle)
            .unwrap();

        // Patch nclx to BT.709 matrix (1) and BT.2020 NCL (9) and verify pixels differ from BT.601.
        let mut bt709 = base.clone();
        bt709[pos..pos + needle.len()].copy_from_slice(b"colrnclx\x00\x01\x00\x01\x00\x01\x80");
        let (img_601, _) = decode_slice(&base).unwrap();
        let (img_709, prof_709) = decode_slice(&bt709).unwrap();
        assert!(prof_709.is_none());
        assert_ne!(img_601.as_bytes(), img_709.as_bytes());

        // PQ (transfer=16) and HLG (transfer=18) with BT.2020 primaries(9)/matrix(9) decode cleanly.
        for trc in [16_u16, 18_u16] {
            let mut hdr = base.clone();
            let mut patch = *needle;
            patch[8..10].copy_from_slice(&9_u16.to_be_bytes());
            patch[10..12].copy_from_slice(&trc.to_be_bytes());
            patch[12..14].copy_from_slice(&9_u16.to_be_bytes());
            hdr[pos..pos + needle.len()].copy_from_slice(&patch);
            let (img, prof) = decode_slice(&hdr).unwrap();
            assert_eq!((img.width(), img.height()), (32, 24));
            assert!(prof.is_none());
        }
    }

    #[test]
    fn iloc_v2_and_essential_clap_are_supported() {
        // Build a minimal AVIF using iloc v2 (32-bit item IDs) and an essential clap property.
        let base = std::fs::read(fixture("monochrome.avif")).unwrap();
        let meta = parse_meta(&Source::Slice(&base).read_meta().unwrap()).unwrap();
        let obu = meta
            .read_item_bytes(
                &Source::Slice(&base).read_meta().unwrap(),
                &mut Source::Slice(&base),
                meta.primary_id,
            )
            .unwrap();

        let mk_box = |kind: &[u8; 4], body: &[u8]| -> Vec<u8> {
            let mut out = Vec::with_capacity(8 + body.len());
            out.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            out
        };
        let mk_full = |kind: &[u8; 4], ver: u8, flags: u32, body: &[u8]| -> Vec<u8> {
            let mut full = Vec::with_capacity(4 + body.len());
            full.extend_from_slice(&((u32::from(ver) << 24) | flags).to_be_bytes());
            full.extend_from_slice(body);
            mk_box(kind, &full)
        };

        let item_id = 70_000_u32;
        let ftyp = mk_box(b"ftyp", b"avif\x00\x00\x00\x00avifmif1");
        let hdlr = mk_full(
            b"hdlr",
            0,
            0,
            &[
                0, 0, 0, 0, b'p', b'i', b'c', b't', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
        );
        let pitm = mk_full(b"pitm", 1, 0, &item_id.to_be_bytes());
        let mut infe_body = Vec::new();
        infe_body.extend_from_slice(&item_id.to_be_bytes());
        infe_body.extend_from_slice(&0_u16.to_be_bytes());
        infe_body.extend_from_slice(b"av01\0");
        let infe = mk_full(b"infe", 3, 0, &infe_body);
        let mut iinf_body = 1_u32.to_be_bytes().to_vec();
        iinf_body.extend_from_slice(&infe);
        let iinf = mk_full(b"iinf", 1, 0, &iinf_body);

        let mut ispe_body = Vec::new();
        ispe_body.extend_from_slice(&64_u32.to_be_bytes());
        ispe_body.extend_from_slice(&48_u32.to_be_bytes());
        let ispe = mk_full(b"ispe", 0, 0, &ispe_body);
        let clap = mk_box(b"clap", &[0_u8; 32]);
        let mut ipco_body = ispe;
        ipco_body.extend_from_slice(&clap);
        let ipco = mk_box(b"ipco", &ipco_body);

        // ipma v1, flags=0: item_id (u32), 2 props: ispe(1), essential clap(0x80 | 2).
        let mut ipma_body = Vec::new();
        ipma_body.extend_from_slice(&1_u32.to_be_bytes());
        ipma_body.extend_from_slice(&item_id.to_be_bytes());
        ipma_body.push(2);
        ipma_body.push(1);
        ipma_body.push(0x80 | 2);
        let ipma = mk_full(b"ipma", 1, 0, &ipma_body);
        let mut iprp_body = ipco;
        iprp_body.extend_from_slice(&ipma);
        let iprp = mk_box(b"iprp", &iprp_body);

        let make_iloc = |mdat_offset: u64| -> Vec<u8> {
            // iloc v2: offset_size=8, length_size=4, base_offset_size=0, index_size=0.
            let mut b = vec![0x84, 0x00];
            b.extend_from_slice(&1_u32.to_be_bytes());
            b.extend_from_slice(&item_id.to_be_bytes());
            b.extend_from_slice(&0_u16.to_be_bytes()); // construction_method = 0
            b.extend_from_slice(&0_u16.to_be_bytes()); // data_ref_index = 0
            b.extend_from_slice(&1_u16.to_be_bytes()); // extent_count = 1
            b.extend_from_slice(&mdat_offset.to_be_bytes());
            b.extend_from_slice(&(obu.len() as u32).to_be_bytes());
            mk_full(b"iloc", 2, 0, &b)
        };

        let make_meta = |off: u64| -> Vec<u8> {
            let mut m = Vec::new();
            m.extend_from_slice(&hdlr);
            m.extend_from_slice(&pitm);
            m.extend_from_slice(&make_iloc(off));
            m.extend_from_slice(&iinf);
            m.extend_from_slice(&iprp);
            mk_full(b"meta", 0, 0, &m)
        };

        let mdat_off = (ftyp.len() + make_meta(0).len() + 8) as u64;
        let mut file = ftyp;
        file.extend_from_slice(&make_meta(mdat_off));
        file.extend_from_slice(&mk_box(b"mdat", &obu));

        assert_eq!(dims_slice(&file).unwrap(), (64, 48));
        let (img, _) = decode_slice(&file).unwrap();
        assert_eq!((img.width(), img.height()), (64, 48));
    }

    #[test]
    #[ignore = "set FLIQ_AVIF_BENCH to a 12 MP AVIF path and run in --release"]
    fn bench_12mp_decode() {
        let path = PathBuf::from(std::env::var("FLIQ_AVIF_BENCH").unwrap());
        let start = std::time::Instant::now();
        let (img, _) = decode(&path).unwrap();
        let elapsed = start.elapsed();
        eprintln!(
            "12MP decode: {}x{} in {:.1} ms",
            img.width(),
            img.height(),
            elapsed.as_secs_f64() * 1000.0
        );
        assert!(elapsed.as_secs_f64() < 2.0, "12MP decode took {elapsed:?}");
    }
}
