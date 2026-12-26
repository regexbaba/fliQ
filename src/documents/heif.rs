use crate::convert::image::Decoded;
use crate::error::{Code, FliqError, Result};
#[cfg(windows)]
use image::DynamicImage;
use std::path::Path;
#[cfg(windows)]
use windows::{
    core::{w, Error, HSTRING},
    Win32::{
        Foundation::{
            GENERIC_READ, RPC_E_CHANGED_MODE, WINCODEC_ERR_COMPONENTNOTFOUND,
            WINCODEC_ERR_UNKNOWNIMAGEFORMAT,
        },
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICBitmapFrameDecode,
            IWICImagingFactory, WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize,
            StructuredStorage::{PropVariantClear, PropVariantToUInt32, PROPVARIANT},
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
        },
    },
};

#[cfg(not(windows))]
pub(crate) fn decode(_path: &Path) -> Result<Decoded> {
    Err(FliqError::document(
        Code::WindowsOnly,
        "HEIF decoding requires Windows WIC HEIF Image Extensions",
    ))
}

#[cfg(windows)]
fn failure(error: Error) -> FliqError {
    match error.code() {
        WINCODEC_ERR_COMPONENTNOTFOUND | WINCODEC_ERR_UNKNOWNIMAGEFORMAT => FliqError::MissingTool(
            "HEIF Image Extensions (Microsoft Store)",
            "https://apps.microsoft.com/detail/9pmmsr1cgpwg",
        ),
        _ => FliqError::document(Code::HeicFailed, format!("Windows HEIF decoder: {error}")),
    }
}

#[cfg(windows)]
struct Apartment(bool);
#[cfg(windows)]
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balance only a successful initialization on this worker.
            unsafe { CoUninitialize() }
        }
    }
}

#[cfg(windows)]
fn orientation(frame: &IWICBitmapFrameDecode) -> Option<image::metadata::Orientation> {
    // SAFETY: query one value at a time, copy the number before clearing it.
    unsafe {
        let reader = frame.GetMetadataQueryReader().ok()?;
        for query in [
            w!("System.Photo.Orientation"),
            w!("/ifd/{ushort=274}"),
            w!("/app1/ifd/{ushort=274}"),
            w!("/exif/ifd/{ushort=274}"),
        ] {
            let mut value = PROPVARIANT::default();
            let n = reader
                .GetMetadataByName(query, &mut value)
                .and_then(|_| PropVariantToUInt32(&value));
            let _ = PropVariantClear(&mut value);
            if let Some(o) = n
                .ok()
                .and_then(|v| u8::try_from(v).ok())
                .and_then(image::metadata::Orientation::from_exif)
            {
                return Some(o);
            }
        }
    }
    None
}

/// The first frame with its size. Bind the apartment first: locals drop in
/// reverse order, and it must outlive the frame.
#[cfg(windows)]
fn open(
    path: &Path,
) -> Result<(
    Apartment,
    IWICImagingFactory,
    IWICBitmapFrameDecode,
    (u32, u32),
)> {
    let path = path.canonicalize()?;
    // SAFETY: every object is created and used on this thread, and all locals
    // are released before the apartment.
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr != RPC_E_CHANGED_MODE {
            hr.ok().map_err(failure)?;
        }
        let apartment = Apartment(hr.is_ok());
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(failure)?;
        let decoder = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(failure)?;
        let frame = decoder.GetFrame(0).map_err(failure)?;
        let mut w = 0;
        let mut h = 0;
        frame.GetSize(&mut w, &mut h).map_err(failure)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 128_000_000 {
            return Err(FliqError::InvalidDimensions);
        }
        Ok((apartment, factory, frame, (w, h)))
    }
}

/// Reads the size without decoding pixels.
#[cfg(windows)]
pub(crate) fn dimensions(path: &Path) -> Option<(u32, u32)> {
    let (_apartment, _factory, _frame, size) = open(path).ok()?;
    Some(size)
}

#[cfg(not(windows))]
pub(crate) fn dimensions(_path: &Path) -> Option<(u32, u32)> {
    None
}

#[cfg(windows)]
fn profile(factory: &IWICImagingFactory, frame: &IWICBitmapFrameDecode) -> Option<Vec<u8>> {
    use crate::convert::icc;
    use windows::core::Interface;
    use windows::Win32::Graphics::Imaging::WICColorContextProfile;
    // SAFETY: WIC fills caller-created contexts. Bound both counts before allocating.
    unsafe {
        let mut count = 0;
        // Empty Rust slices have non-null pointers. WIC requires NULL for size queries.
        (frame.vtable().GetColorContexts)(frame.as_raw(), 0, std::ptr::null_mut(), &mut count)
            .ok()
            .ok()?;
        if !(1..=16).contains(&count) {
            return None;
        }
        let mut contexts = Vec::with_capacity(count as usize);
        for _ in 0..count {
            contexts.push(Some(factory.CreateColorContext().ok()?));
        }
        frame.GetColorContexts(&mut contexts, &mut count).ok()?;
        if count as usize != contexts.len() {
            return None;
        }
        for context in contexts {
            let context = context?;
            if context.GetType().ok()? != WICColorContextProfile {
                continue;
            }
            let mut size = 0;
            (context.vtable().GetProfileBytes)(
                context.as_raw(),
                0,
                std::ptr::null_mut(),
                &mut size,
            )
            .ok()
            .ok()?;
            if size == 0 || size as usize > icc::MAX_SIZE {
                return None;
            }
            let mut bytes = vec![0; size as usize];
            context.GetProfileBytes(&mut bytes, &mut size).ok()?;
            if size as usize != bytes.len() {
                return None;
            }
            return icc::keep(bytes);
        }
        None
    }
}

#[cfg(windows)]
pub(crate) fn decode(path: &Path) -> Result<Decoded> {
    let (_apartment, factory, frame, (w, h)) = open(path)?;
    // SAFETY: the backing slice has exactly height * stride bytes and lives
    // through CopyPixels.
    unsafe {
        let source =
            WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame).map_err(failure)?;
        let mut pixels = image::RgbaImage::new(w, h);
        source
            .CopyPixels(std::ptr::null(), w * 4, pixels.as_mut())
            .map_err(failure)?;
        let image = match orientation(&frame) {
            // Photos from a phone are large and usually lie on their side.
            Some(o) if o.to_exif() >= 5 => {
                DynamicImage::ImageRgba8(crate::convert::image::quarter_turn(pixels, o))
            }
            turn => {
                let mut image = DynamicImage::ImageRgba8(pixels);
                image.apply_orientation(turn.unwrap_or(image::metadata::Orientation::NoTransforms));
                image
            }
        };
        Ok((image, profile(&factory, &frame)))
    }
}

#[cfg(windows)]
#[test]
fn wic_reads_frame_profile_without_heif_extension() {
    use image::{codecs::jpeg::JpegEncoder, ImageEncoder};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("photo.jpg");
    let profile = moxcms::ColorProfile::new_display_p3().encode().unwrap();
    for data in [None, Some(profile)] {
        let mut encoder = JpegEncoder::new(std::fs::File::create(&path).unwrap());
        if let Some(bytes) = &data {
            encoder.set_icc_profile(bytes.clone()).unwrap();
        }
        image::RgbImage::new(8, 8)
            .write_with_encoder(encoder)
            .unwrap();
        assert_eq!(decode(&path).unwrap().1, data);
    }
}

#[cfg(windows)]
#[test]
fn missing_codec_has_store_link() {
    let e = failure(Error::from_hresult(WINCODEC_ERR_COMPONENTNOTFOUND));
    assert!(e.to_string().contains("HEIF Image Extensions"));
    assert!(e.to_string().contains("apps.microsoft.com"));
}

#[cfg(not(windows))]
#[test]
fn heif_needs_windows() {
    let e = decode(Path::new("photo.heic")).unwrap_err();
    assert!(e.to_string().contains("Windows WIC"), "{e}");
}
