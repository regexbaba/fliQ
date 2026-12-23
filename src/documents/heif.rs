use crate::error::{Code, FliqError, Result};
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
pub(super) fn decode(_path: &Path) -> Result<DynamicImage> {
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

#[cfg(windows)]
pub(super) fn decode(path: &Path) -> Result<DynamicImage> {
    let path = path.canonicalize()?;
    // SAFETY: WIC objects are local to this COM apartment, the backing slice
    // has exactly height * stride bytes and lives through CopyPixels.
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr != RPC_E_CHANGED_MODE {
            hr.ok().map_err(failure)?;
        }
        let _apartment = Apartment(hr.is_ok());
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
        let source =
            WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame).map_err(failure)?;
        let mut pixels = image::RgbaImage::new(w, h);
        source
            .CopyPixels(std::ptr::null(), w * 4, pixels.as_mut())
            .map_err(failure)?;
        let mut image = DynamicImage::ImageRgba8(pixels);
        if let Some(o) = orientation(&frame) {
            image.apply_orientation(o);
        }
        Ok(image)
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
