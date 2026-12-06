//! Local OCR of reward titles in a full screenshot explicitly selected by the user.
use std::path::Path;

pub(crate) fn recognize_slot_candidates(
    path: &Path,
    slots: usize,
) -> Result<Vec<Vec<String>>, String> {
    if !(1..=4).contains(&slots) {
        return Err("Indiquez entre une et quatre récompenses visibles.".into());
    }
    native::recognize(path, slots)
}

#[cfg(windows)]
pub(crate) fn recognize_frame_layouts(
    bytes: &[u8],
    deadline: std::time::Instant,
) -> Result<Vec<Vec<Vec<String>>>, String> {
    native::with_decoder(bytes, |decoder, engine, width, height| {
        (1..=4)
            .rev()
            .map(|count| {
                if std::time::Instant::now() >= deadline {
                    return Err("Délai de reconnaissance dépassé.".into());
                }
                native::read_layout(decoder, engine, width, height, count, Some(deadline))
            })
            .collect()
    })
}

#[cfg(not(windows))]
mod native {
    use super::*;

    pub(super) fn recognize(_path: &Path, _slots: usize) -> Result<Vec<Vec<String>>, String> {
        Err("La reconnaissance locale des captures est disponible sous Windows.".into())
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{fs::File, io::Read};
    use windows::{
        core::{Result as WinResult, HSTRING},
        Globalization::Language,
        Graphics::Imaging::{
            BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapInterpolationMode,
            BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode,
            SoftwareBitmap,
        },
        Media::Ocr::OcrEngine,
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    };

    const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
    const MAX_PIXELS: u64 = 24 * 1024 * 1024;
    const MAX_TITLE_CHARS: usize = 180;
    // Title geometry from services/rewardScannerImage.ts at the reference 99% game UI scale.
    const CARD_LEFTS: [&[f64]; 4] = [
        &[0.439],
        &[0.3755, 0.5025],
        &[0.312, 0.439, 0.566],
        &[0.245, 0.372, 0.499, 0.626],
    ];
    const CARD_WIDTH: f64 = 0.122;
    const TITLE_TOP: f64 = 0.225 + 0.225 * 0.70;
    const TITLE_HEIGHT: f64 = 0.225 * 0.18;

    #[derive(Clone, Copy)]
    enum Preprocess {
        Raw,
        Contrast,
        Gold,
    }

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: balances the successful RoInitialize on this same thread.
            unsafe { RoUninitialize() };
        }
    }

    fn win<T>(result: WinResult<T>, step: &str) -> Result<T, String> {
        result.map_err(|error| format!("{step} ({:#x}).", error.code().0))
    }

    fn file_bytes(path: &Path) -> Result<Vec<u8>, String> {
        let file = File::open(path).map_err(|_| "Impossible d’ouvrir la capture.".to_owned())?;
        let meta = file
            .metadata()
            .map_err(|_| "Impossible de lire la capture.".to_owned())?;
        if !meta.is_file() || meta.len() == 0 {
            return Err("Choisissez une image non vide.".into());
        }
        if meta.len() > MAX_FILE_BYTES {
            return Err("Capture trop volumineuse (maximum 20 Mio).".into());
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        file.take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Impossible de lire la capture.".to_owned())?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err("Capture trop volumineuse (maximum 20 Mio).".into());
        }
        if !(bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || bytes.starts_with(&[0xff, 0xd8, 0xff])
            || bytes.starts_with(b"BM"))
        {
            return Err("Image PNG, JPEG ou BMP attendue.".into());
        }
        Ok(bytes)
    }

    fn engine() -> Result<OcrEngine, String> {
        // Prefer the Windows profile, then the supported names in the catalog.
        if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
            return Ok(engine);
        }
        for tag in ["fr-FR", "en-US"] {
            if let Ok(language) = Language::CreateLanguage(&HSTRING::from(tag)) {
                if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
                    return Ok(engine);
                }
            }
        }
        Err("Aucune langue de reconnaissance optique Windows n’est disponible.".into())
    }

    fn title_bounds(width: u32, height: u32, slots: usize) -> Vec<BitmapBounds> {
        let (width, height) = (f64::from(width), f64::from(height));
        let canvas_width = width.min(height * 16.0 / 9.0);
        let canvas_height = height.min(width * 9.0 / 16.0);
        let left = (width - canvas_width) / 2.0;
        let top = (height - canvas_height) / 2.0;
        CARD_LEFTS[slots - 1]
            .iter()
            .map(|&x| BitmapBounds {
                X: (left + x * canvas_width).round() as u32,
                Y: (top + TITLE_TOP * canvas_height).round() as u32,
                Width: (CARD_WIDTH * canvas_width).round() as u32,
                Height: (TITLE_HEIGHT * canvas_height).round() as u32,
            })
            .collect()
    }

    fn normalize_title(pixels: &mut [u8], mode: Preprocess) {
        if matches!(mode, Preprocess::Gold) {
            for pixel in pixels.chunks_exact_mut(4) {
                let [blue, green, red, _] = [pixel[0], pixel[1], pixel[2], pixel[3]];
                let is_gold =
                    green >= 120 && red.saturating_sub(blue) >= 38 && red.abs_diff(green) <= 55;
                let color = if is_gold { 0 } else { 255 };
                pixel.copy_from_slice(&[color, color, color, 255]);
            }
            return;
        }
        let mut histogram = [0_u32; 256];
        for pixel in pixels.chunks_exact_mut(4) {
            let [blue, green, red, _] = [pixel[0], pixel[1], pixel[2], pixel[3]];
            let gray =
                ((u32::from(blue) * 11 + u32::from(green) * 59 + u32::from(red) * 30) / 100) as u8;
            histogram[usize::from(gray)] += 1;
            pixel[0] = gray;
        }
        let size = (pixels.len() / 4) as u32;
        let sum: u64 = histogram
            .iter()
            .enumerate()
            .map(|(i, count)| i as u64 * u64::from(*count))
            .sum();
        let mut count = 0;
        let mut low_sum = 0;
        let mut best = 0.;
        let mut threshold = 127;
        let mut dark_background = true;
        for (i, n) in histogram.into_iter().enumerate() {
            count += n;
            low_sum += i as u64 * u64::from(n);
            if count == 0 || count == size {
                continue;
            }
            let low = f64::from(count);
            let high = f64::from(size - count);
            let score = low * high * (low_sum as f64 / low - (sum - low_sum) as f64 / high).powi(2);
            if score > best {
                best = score;
                threshold = i as u8;
                dark_background = count > size / 2;
            }
        }
        for pixel in pixels.chunks_exact_mut(4) {
            let bg = (pixel[0] <= threshold) == dark_background;
            let color = if bg { 255 } else { 0 };
            pixel.copy_from_slice(&[color, color, color, 255]);
        }
    }

    fn read_title(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Result<Option<String>, String> {
        let text = win(
            engine
                .RecognizeAsync(bitmap)
                .and_then(|op| op.get())
                .and_then(|result| result.Text()),
            "Reconnaissance du texte",
        )?
        .to_string_lossy();
        let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
        Ok(
            (!normalized.is_empty() && normalized.chars().count() <= MAX_TITLE_CHARS)
                .then_some(normalized),
        )
    }

    fn crop_title(
        decoder: &BitmapDecoder,
        bounds: BitmapBounds,
        width: u32,
        height: u32,
        mode: Preprocess,
    ) -> Result<SoftwareBitmap, String> {
        let transform = win(BitmapTransform::new(), "Préparation de l’image")?;
        win(
            transform.SetScaledWidth(width),
            "Mise à l’échelle de l’image",
        )?;
        win(
            transform.SetScaledHeight(height),
            "Mise à l’échelle de l’image",
        )?;
        win(
            transform.SetInterpolationMode(BitmapInterpolationMode::Fant),
            "Interpolation de l’image",
        )?;
        win(transform.SetBounds(bounds), "Découpage de la récompense")?;
        if matches!(mode, Preprocess::Raw) {
            return win(
                decoder
                    .GetSoftwareBitmapTransformedAsync(
                        BitmapPixelFormat::Bgra8,
                        BitmapAlphaMode::Ignore,
                        &transform,
                        ExifOrientationMode::IgnoreExifOrientation,
                        ColorManagementMode::DoNotColorManage,
                    )
                    .and_then(|op| op.get()),
                "Lecture de la zone de récompense",
            );
        }
        let mut pixels = win(
            decoder
                .GetPixelDataTransformedAsync(
                    BitmapPixelFormat::Bgra8,
                    BitmapAlphaMode::Ignore,
                    &transform,
                    ExifOrientationMode::IgnoreExifOrientation,
                    ColorManagementMode::DoNotColorManage,
                )
                .and_then(|op| op.get())
                .and_then(|provider| provider.DetachPixelData()),
            "Lecture de la zone de récompense",
        )?;
        let output = win(DataWriter::new(), "Création du flux de la récompense")?;
        normalize_title(&mut pixels, mode);
        win(output.WriteBytes(&pixels), "Copie de la récompense")?;
        let pixels = win(output.DetachBuffer(), "Lecture de la récompense")?;
        win(
            SoftwareBitmap::CreateCopyFromBuffer(
                &pixels,
                BitmapPixelFormat::Bgra8,
                bounds.Width as i32,
                bounds.Height as i32,
            ),
            "Préparation du texte",
        )
    }

    pub(super) fn recognize(path: &Path, slots: usize) -> Result<Vec<Vec<String>>, String> {
        let bytes = file_bytes(path)?;
        with_decoder(&bytes, |decoder, engine, width, height| {
            read_layout(decoder, engine, width, height, slots, None)
        })
    }

    pub(super) fn with_decoder<T>(
        bytes: &[u8],
        read: impl FnOnce(&BitmapDecoder, &OcrEngine, u32, u32) -> Result<T, String>,
    ) -> Result<T, String> {
        // SAFETY: called from a worker thread and paired with the apartment guard.
        win(
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) },
            "Initialisation de l’OCR",
        )?;
        let _apartment = Apartment;
        let engine = engine()?;
        let stream = win(InMemoryRandomAccessStream::new(), "Création du flux image")?;
        let output = win(stream.GetOutputStreamAt(0), "Ouverture du flux image")?;
        let writer = win(
            DataWriter::CreateDataWriter(&output),
            "Création du flux image",
        )?;
        win(writer.WriteBytes(bytes), "Copie de l’image")?;
        let stored = win(
            writer.StoreAsync().and_then(|op| op.get()),
            "Copie de l’image",
        )?;
        if stored as usize != bytes.len() {
            return Err("La capture n’a pas été entièrement chargée.".into());
        }
        win(stream.Seek(0), "Positionnement du lecteur d’image")?;
        let decoder = win(
            BitmapDecoder::CreateAsync(&stream).and_then(|op| op.get()),
            "Décodage de l’image",
        )?;
        let width = win(decoder.PixelWidth(), "Lecture de la largeur")?;
        let height = win(decoder.PixelHeight(), "Lecture de la hauteur")?;
        if width < 600 || height < 300 || u64::from(width) * u64::from(height) > MAX_PIXELS {
            return Err("Capture complète attendue, d’au moins 600 × 300 pixels et d’au plus 24 mégapixels.".into());
        }

        read(&decoder, &engine, width, height)
    }

    pub(super) fn read_layout(
        decoder: &BitmapDecoder,
        engine: &OcrEngine,
        width: u32,
        height: u32,
        slots: usize,
        deadline: Option<std::time::Instant>,
    ) -> Result<Vec<Vec<String>>, String> {
        let limit = win(OcrEngine::MaxImageDimension(), "Lecture de la limite OCR")?;
        let mut candidates = vec![Vec::new(); slots];
        // Crop after scaling, in the coordinates of the transformed image.
        // Different readings allow exact catalog validation downstream without guessing.
        use Preprocess::{Contrast, Gold, Raw};
        for (reference_width, mode) in [
            (1920.0, Raw),
            (4608.0, Raw),
            (4608.0, Contrast),
            (4608.0, Gold),
        ] {
            let scale = (reference_width / f64::from(width)).clamp(1.0, 3.0);
            let scaled_width = (f64::from(width) * scale).round() as u32;
            let scaled_height = (f64::from(height) * scale).round() as u32;
            for (bounds, slot) in title_bounds(scaled_width, scaled_height, slots)
                .into_iter()
                .zip(&mut candidates)
            {
                if deadline.is_some_and(|deadline| std::time::Instant::now() >= deadline) {
                    return Err("Délai de reconnaissance dépassé.".into());
                }
                if bounds.Width > limit || bounds.Height > limit {
                    return Err("Zone de récompense trop grande pour l’OCR Windows.".into());
                }
                let bitmap = crop_title(decoder, bounds, scaled_width, scaled_height, mode)?;
                if let Some(text) = read_title(engine, &bitmap)?.filter(|text| !slot.contains(text))
                {
                    slot.push(text);
                }
            }
        }
        Ok(candidates)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn widens_only_the_off_axis_padding_and_preserves_four_slots() {
            let regular = title_bounds(1920, 1080, 4);
            let ultrawide = title_bounds(2560, 1080, 4);
            assert_eq!(ultrawide.len(), 4);
            for (base, wide) in regular.iter().zip(ultrawide) {
                assert_eq!(wide.X, base.X + 320);
                assert_eq!(wide.Y, base.Y);
                assert_eq!(wide.Width, base.Width);
                assert_eq!(wide.Height, base.Height);
            }
        }

        #[test]
        fn rejects_invalid_slot_count_before_opening_a_file() {
            assert!(recognize_slot_candidates(Path::new("unused.png"), 0)
                .unwrap_err()
                .contains("quatre"));
        }
    }
}
