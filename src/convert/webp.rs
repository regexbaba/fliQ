//! Lossy WebP encoding without libwebp's full-size ARGB copy.
//!
//! The `webp` crate always imports pixels as 32-bit ARGB, which libwebp then
//! converts to YUV before encoding. libwebp can import RGB and RGBA straight to
//! YUV through the same conversion, so the output is byte for byte the same.
use crate::error::{FliqError, Result};
use image::{DynamicImage, RgbaImage};
use libwebp_sys::{
    WebPAnimEncoder, WebPAnimEncoderAdd, WebPAnimEncoderAssemble, WebPAnimEncoderDelete,
    WebPAnimEncoderNewInternal, WebPAnimEncoderOptionsInitInternal, WebPConfig, WebPData,
    WebPDataClear, WebPEncCSP, WebPEncode, WebPEncodingError, WebPGetMuxABIVersion,
    WebPMemoryWrite, WebPMemoryWriter, WebPMemoryWriterClear, WebPMemoryWriterInit, WebPPicture,
    WebPPictureAlloc, WebPPictureFree, WebPPictureImportRGB, WebPPictureImportRGBA,
    WEBP_MAX_DIMENSION,
};

fn pixels(image: &DynamicImage) -> Result<(&[u8], u32, u32, usize)> {
    let (raw, channels) = match image {
        DynamicImage::ImageRgb8(rgb) => (rgb.as_raw(), 3),
        DynamicImage::ImageRgba8(rgba) => (rgba.as_raw(), 4),
        _ => return Err(FliqError::UnsupportedFormat),
    };
    Ok((raw, image.width(), image.height(), channels))
}

/// Lossless WebP is stored as ARGB, so the `webp` crate's import fits it.
pub(super) fn encode_lossless(image: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let (raw, width, height, channels) = pixels(image)?;
    let encoder = if channels == 3 {
        ::webp::Encoder::from_rgb(raw, width, height)
    } else {
        ::webp::Encoder::from_rgba(raw, width, height)
    };
    let data = encoder
        .encode_simple(true, f32::from(quality))
        .map_err(FliqError::Webp)?;
    Ok(data.to_vec())
}

struct Writer(WebPMemoryWriter);

impl Drop for Writer {
    fn drop(&mut self) {
        // SAFETY: initialized in encode and never cleared elsewhere.
        unsafe { WebPMemoryWriterClear(&mut self.0) }
    }
}

/// YUV planes owned by libwebp. The source pixels are no longer needed.
pub(super) struct Picture(WebPPicture);

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: the picture was initialized by WebPPicture::new.
        unsafe { WebPPictureFree(&mut self.0) }
    }
}

impl Picture {
    /// Copy an RGB8 or RGBA8 image into libwebp's planes.
    pub(super) fn import(image: &DynamicImage) -> Result<Self> {
        let (raw, width, height, channels) = pixels(image)?;
        Self::load(raw, width, height, channels, false)
    }

    /// The same as `import`, but the pixels are freed while they are copied.
    pub(super) fn consume(image: DynamicImage) -> Result<Self> {
        let (raw, width, height, channels) = pixels(&image)?;
        let mut whole = Self::empty(width, height)?;
        let stride = width as usize * channels;
        let opaque = channels == 3 || raw.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
        whole.0.use_argb = 0;
        whole.0.colorspace = if opaque {
            WebPEncCSP::WEBP_YUV420
        } else {
            WebPEncCSP::WEBP_YUV420A
        };
        // SAFETY: the picture is initialized and has a valid size.
        if unsafe { WebPPictureAlloc(&mut whole.0) } == 0 {
            return Err(FliqError::Webp(whole.0.error_code));
        }
        let mut raw = image.into_bytes();
        let rows = super::strips::rows(stride);
        let mut bottom = height as usize;
        while bottom > 0 {
            let top = (bottom - 1) / rows * rows;
            let piece = &raw[top * stride..bottom * stride];
            let part = Self::load(piece, width, (bottom - top) as u32, channels, false)?;
            whole.put(&part, top);
            drop(part);
            super::strips::cut(&mut raw, top, stride);
            bottom = top;
        }
        Ok(whole)
    }

    /// Copies the planes of a part of the picture that starts at the even row
    /// `top`.
    fn put(&mut self, part: &Self, top: usize) {
        let (to, from) = (&self.0, &part.0);
        let (width, height) = (from.width as usize, from.height as usize);
        assert!(
            from.width == to.width && top.is_multiple_of(2) && top + height <= to.height as usize
        );
        let full = (width, height, top);
        let half = (width.div_ceil(2), height.div_ceil(2), top / 2);
        let planes = [
            (to.y, to.y_stride, from.y, from.y_stride, full),
            (to.u, to.uv_stride, from.u, from.uv_stride, half),
            (to.v, to.uv_stride, from.v, from.uv_stride, half),
            (to.a, to.a_stride, from.a, from.a_stride, full),
        ];
        for (to, to_stride, from, from_stride, (width, height, top)) in planes {
            if to.is_null() {
                continue;
            }
            for y in 0..height {
                // SAFETY: libwebp allocated both planes for these sizes, and
                // the part lies inside the whole picture, checked above.
                unsafe {
                    let to = to.add((top + y) * to_stride as usize);
                    if from.is_null() {
                        // This part has no transparent pixel.
                        to.write_bytes(255, width);
                    } else {
                        let from = from.add(y * from_stride as usize);
                        std::ptr::copy_nonoverlapping(from, to, width);
                    }
                }
            }
        }
    }

    fn empty(width: u32, height: u32) -> Result<Self> {
        let max = WEBP_MAX_DIMENSION;
        if width == 0 || height == 0 || width > max || height > max {
            return Err(FliqError::Webp(
                WebPEncodingError::VP8_ENC_ERROR_BAD_DIMENSION,
            ));
        }
        let mut picture = Self(WebPPicture::new().map_err(|()| FliqError::InvalidDimensions)?);
        picture.0.width = width as i32;
        picture.0.height = height as i32;
        Ok(picture)
    }

    fn load(raw: &[u8], width: u32, height: u32, channels: usize, argb: bool) -> Result<Self> {
        let mut picture = Self::empty(width, height)?;
        let stride = width as usize * channels;
        // An ImageBuffer may own more bytes than its dimensions need.
        assert!(raw.len() >= stride * height as usize);
        let import = if channels == 3 {
            WebPPictureImportRGB
        } else {
            WebPPictureImportRGBA
        };
        picture.0.use_argb = argb.into();
        // SAFETY: the slice holds height rows of stride bytes, checked above,
        // and libwebp copies the pixels into planes that it allocates.
        if unsafe { import(&mut picture.0, raw.as_ptr(), stride as i32) } == 0 {
            return Err(FliqError::Webp(picture.0.error_code));
        }
        Ok(picture)
    }

    pub(super) fn encode(mut self, quality: u8) -> Result<Vec<u8>> {
        let mut config = WebPConfig::new().map_err(|()| FliqError::InvalidDimensions)?;
        config.quality = f32::from(quality);
        // SAFETY: a zeroed writer is valid storage for WebPMemoryWriterInit.
        let mut writer = Writer(unsafe { std::mem::zeroed() });
        unsafe { WebPMemoryWriterInit(&mut writer.0) };
        self.0.writer = Some(WebPMemoryWrite);
        self.0.custom_ptr = (&raw mut writer.0).cast();
        // SAFETY: config, picture and writer all outlive this call.
        if unsafe { WebPEncode(&config, &mut self.0) } == 0 {
            return Err(FliqError::Webp(self.0.error_code));
        }
        if writer.0.mem.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: libwebp wrote size initialized bytes at mem.
        Ok(unsafe { std::slice::from_raw_parts(writer.0.mem, writer.0.size) }.to_vec())
    }
}

/// An animation that libwebp compresses frame by frame.
pub(super) struct Animation {
    encoder: *mut WebPAnimEncoder,
    config: WebPConfig,
}

impl Drop for Animation {
    fn drop(&mut self) {
        // SAFETY: created in new and released only here.
        unsafe { WebPAnimEncoderDelete(self.encoder) }
    }
}

struct Assembled(WebPData);

impl Drop for Assembled {
    fn drop(&mut self) {
        // SAFETY: libwebp allocated the bytes, or they are null.
        unsafe { WebPDataClear(&mut self.0) }
    }
}

impl Animation {
    /// `plays` counts every run of the animation, 0 repeats forever.
    pub(super) fn new(
        (width, height): (u32, u32),
        plays: u32,
        lossless: bool,
        quality: u8,
    ) -> Result<Self> {
        let max = WEBP_MAX_DIMENSION;
        if width == 0 || height == 0 || width > max || height > max {
            return Err(FliqError::Webp(
                WebPEncodingError::VP8_ENC_ERROR_BAD_DIMENSION,
            ));
        }
        let mut config = WebPConfig::new().map_err(|()| FliqError::InvalidDimensions)?;
        config.lossless = lossless.into();
        config.quality = f32::from(quality);
        let abi = WebPGetMuxABIVersion();
        // SAFETY: the options are plain data that libwebp initializes before
        // use, and it copies them into the encoder.
        let encoder = unsafe {
            let mut options = std::mem::zeroed();
            if WebPAnimEncoderOptionsInitInternal(&mut options, abi) == 0 {
                return Err(FliqError::Webp(
                    WebPEncodingError::VP8_ENC_ERROR_INVALID_CONFIGURATION,
                ));
            }
            options.anim_params.loop_count = plays.min(65_535) as i32;
            WebPAnimEncoderNewInternal(width as i32, height as i32, &options, abi)
        };
        if encoder.is_null() {
            return Err(FliqError::Webp(
                WebPEncodingError::VP8_ENC_ERROR_OUT_OF_MEMORY,
            ));
        }
        Ok(Self { encoder, config })
    }

    /// Show `image` from `at` milliseconds until the next frame.
    pub(super) fn add(&mut self, image: &RgbaImage, at: i32) -> Result<()> {
        // The animation encoder compares frames as ARGB.
        let mut picture = Picture::load(image, image.width(), image.height(), 4, true)?;
        // SAFETY: the encoder is live and keeps no reference to the picture.
        if unsafe { WebPAnimEncoderAdd(self.encoder, &mut picture.0, at, &self.config) } == 0 {
            return Err(FliqError::Webp(match picture.0.error_code {
                WebPEncodingError::VP8_ENC_OK => WebPEncodingError::VP8_ENC_ERROR_OUT_OF_MEMORY,
                error => error,
            }));
        }
        Ok(())
    }

    pub(super) fn finish(self, end: i32, write: impl FnOnce(&[u8]) -> Result<()>) -> Result<()> {
        let mut data = Assembled(WebPData::default());
        // SAFETY: a null frame ends the last one, and data outlives both calls.
        let done = unsafe {
            WebPAnimEncoderAdd(self.encoder, std::ptr::null_mut(), end, std::ptr::null()) != 0
                && WebPAnimEncoderAssemble(self.encoder, &mut data.0) != 0
        };
        if !done || data.0.bytes.is_null() {
            return Err(FliqError::Webp(
                WebPEncodingError::VP8_ENC_ERROR_OUT_OF_MEMORY,
            ));
        }
        // SAFETY: libwebp wrote size initialized bytes.
        write(unsafe { std::slice::from_raw_parts(data.0.bytes, data.0.size) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbImage;

    // Gradients, noise and hidden colors under full transparency.
    fn sample(width: u32, height: u32, alpha: bool) -> DynamicImage {
        let mut seed = 22u32;
        let rgba = RgbaImage::from_fn(width, height, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let a = [0, 90, 255, (seed >> 24) as u8][((x / 9 + y / 7) % 4) as usize];
            image::Rgba([x as u8, (y * 3) as u8, (seed >> 16) as u8, a])
        });
        let image = DynamicImage::ImageRgba8(rgba);
        if alpha {
            image
        } else {
            DynamicImage::ImageRgb8(image.into_rgb8())
        }
    }

    #[test]
    fn direct_import_matches_the_argb_path_byte_for_byte() {
        for (w, h) in [(1, 1), (1, 7), (2, 2), (31, 17), (64, 33), (257, 130)] {
            for alpha in [false, true] {
                let image = sample(w, h, alpha);
                let raw = image.as_bytes();
                for quality in [0, 45, 85, 100] {
                    let reference = if alpha {
                        ::webp::Encoder::from_rgba(raw, w, h)
                    } else {
                        ::webp::Encoder::from_rgb(raw, w, h)
                    }
                    .encode_simple(false, f32::from(quality))
                    .unwrap();
                    assert_eq!(
                        Picture::import(&image).unwrap().encode(quality).unwrap(),
                        &*reference,
                        "{w}x{h} alpha {alpha} quality {quality}"
                    );
                }
            }
        }
    }

    #[test]
    fn freeing_the_pixels_early_changes_nothing() {
        // Several pieces, with an odd last row and an odd last column.
        let (w, h) = (1601, 1203);
        let opaque_top = DynamicImage::ImageRgba8(RgbaImage::from_fn(w, h, |x, y| {
            let a = if y < 900 { 255 } else { (x / 8) as u8 };
            image::Rgba([x as u8, y as u8, (x * y / 64) as u8, a])
        }));
        let opaque = DynamicImage::ImageRgba8(sample(w, h, false).into_rgba8());
        for image in [
            sample(w, h, false),
            sample(w, h, true),
            sample(31, 17, true),
            sample(1, 1, false),
            opaque_top,
            opaque,
        ] {
            let expected = Picture::import(&image).unwrap().encode(80).unwrap();
            assert!(Picture::consume(image).unwrap().encode(80).unwrap() == expected);
        }
    }

    #[test]
    fn unsupported_sizes_and_layouts_are_rejected_before_import() {
        for (w, h) in [(0, 1), (1, 0), (16384, 1), (1, 16384)] {
            assert!(matches!(
                Picture::import(&DynamicImage::ImageRgb8(RgbImage::new(w, h))),
                Err(FliqError::Webp(
                    WebPEncodingError::VP8_ENC_ERROR_BAD_DIMENSION
                ))
            ));
        }
        assert!(matches!(
            Picture::import(&DynamicImage::new_luma8(2, 2)),
            Err(FliqError::UnsupportedFormat)
        ));
        let widest = DynamicImage::ImageRgb8(RgbImage::new(16383, 1));
        assert!(Picture::import(&widest).unwrap().encode(80).is_ok());
    }
}
