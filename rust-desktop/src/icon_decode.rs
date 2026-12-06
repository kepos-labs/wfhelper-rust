use std::{fmt, ptr::null};
use windows::{
    core::Error,
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
            IWICPalette, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
            WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_MULTITHREADED,
        },
    },
};

const MAX_COMPRESSED_BYTES: usize = 4 * 1024 * 1024;
const MAX_SOURCE_EDGE: u32 = 4096;
const MAX_SOURCE_PIXELS: u64 = 4 * 1024 * 1024;
const MAX_THUMBNAIL_EDGE: u32 = 256;

#[derive(Debug, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    /// Top-down premultiplied BGRA, with exactly `width * 4` bytes per row.
    pub pixels: Vec<u8>,
}

#[derive(Debug)]
pub enum DecodeError {
    InputSize,
    Dimensions,
    UnsupportedFormat,
    Windows(Error),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputSize => formatter.write_str("Taille du fichier d’icône hors limites"),
            Self::Dimensions => formatter.write_str("Dimensions de l’icône hors limites"),
            Self::UnsupportedFormat => formatter.write_str("Format d’icône non pris en charge"),
            Self::Windows(error) => write!(
                formatter,
                "Décodage de l’icône impossible ({:#x})",
                error.code().0
            ),
        }
    }
}

impl std::error::Error for DecodeError {}

impl From<Error> for DecodeError {
    fn from(error: Error) -> Self {
        Self::Windows(error)
    }
}

struct ComApartment(bool);

impl ComApartment {
    fn init() -> Result<Self, DecodeError> {
        // SAFETY: null is the required reserved argument; the guard balances a
        // successful initialization on this same thread.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result == RPC_E_CHANGED_MODE {
            // A caller already initialized this thread in a different apartment.
            return Ok(Self(false));
        }
        result.ok()?;
        Ok(Self(true))
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: this guard holds one successful CoInitializeEx count.
            unsafe { CoUninitialize() };
        }
    }
}

/// Decodes the first PNG, JPEG, or WebP frame via the installed Windows codec.
/// The returned thumbnail preserves aspect ratio and never upscales the icon.
pub fn decode_thumbnail(encoded: &[u8], max_edge: u32) -> Result<Thumbnail, DecodeError> {
    if encoded.is_empty() || encoded.len() > MAX_COMPRESSED_BYTES {
        return Err(DecodeError::InputSize);
    }
    if max_edge == 0 || max_edge > MAX_THUMBNAIL_EDGE {
        return Err(DecodeError::Dimensions);
    }
    if !(encoded.starts_with(b"\x89PNG\r\n\x1a\n")
        || encoded.starts_with(b"\xff\xd8\xff")
        || (encoded.starts_with(b"RIFF") && encoded.get(8..12) == Some(b"WEBP")))
    {
        return Err(DecodeError::UnsupportedFormat);
    }

    let _apartment = ComApartment::init()?;
    // SAFETY: All WIC interfaces remain on this thread and are dropped before
    // the apartment guard. The decoder only reads the input slice, whose
    // lifetime covers the stream and every derived WIC interface.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(encoded)?;
        let decoder =
            factory.CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        if width == 0
            || height == 0
            || width > MAX_SOURCE_EDGE
            || height > MAX_SOURCE_EDGE
            || u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS
        {
            return Err(DecodeError::Dimensions);
        }

        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None::<&IWICPalette>,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let longest = width.max(height);
        if longest <= max_edge {
            let stride = width * 4;
            let mut pixels = vec![0; (height * stride) as usize];
            converter.CopyPixels(null(), stride, &mut pixels)?;
            return Ok(Thumbnail {
                width,
                height,
                pixels,
            });
        }

        width = ((width * max_edge + longest / 2) / longest).max(1);
        height = ((height * max_edge + longest / 2) / longest).max(1);
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&converter, width, height, WICBitmapInterpolationModeFant)?;
        let stride = width * 4;
        let mut pixels = vec![0; (height * stride) as usize];
        scaler.CopyPixels(null(), stride, &mut pixels)?;
        Ok(Thumbnail {
            width,
            height,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Two rows of RGBA pixels with partial, full, and zero alpha.
    const RGBA_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 6,
        0, 0, 0, 114, 182, 13, 36, 0, 0, 0, 26, 73, 68, 65, 84, 120, 156, 99, 56, 145, 98, 212,
        160, 81, 241, 225, 63, 131, 136, 134, 13, 67, 128, 134, 72, 3, 0, 62, 246, 5, 242, 43, 116,
        88, 78, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    #[test]
    fn decodes_png_to_top_down_premultiplied_bgra() {
        let thumb = decode_thumbnail(RGBA_PNG, 16).unwrap();
        assert_eq!((thumb.width, thumb.height), (2, 2));
        assert_eq!(
            thumb.pixels,
            [25, 50, 100, 128, 240, 120, 40, 255, 0, 0, 0, 0, 10, 20, 40, 128]
        );
    }

    #[test]
    fn scales_within_bounds_and_rejects_unsupported_input() {
        let thumb = decode_thumbnail(RGBA_PNG, 1).unwrap();
        assert_eq!((thumb.width, thumb.height, thumb.pixels.len()), (1, 1, 4));
        assert!(thumb.pixels[..3]
            .iter()
            .all(|color| *color <= thumb.pixels[3]));
        assert!(matches!(
            decode_thumbnail(RGBA_PNG, 0),
            Err(DecodeError::Dimensions)
        ));
        assert!(matches!(
            decode_thumbnail(b"<svg/>", 80),
            Err(DecodeError::UnsupportedFormat)
        ));
    }
}
