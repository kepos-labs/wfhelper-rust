//! Local OCR of relic picker labels and reward titles from in-memory frames or a selected image.
#[cfg(all(test, windows))]
use std::path::Path;

const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;

pub(crate) fn validate_image(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Capture trop volumineuse (maximum 20 Mio).".into());
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"BM")
    {
        Ok(())
    } else {
        Err("Image PNG, JPEG ou BMP attendue.".into())
    }
}

#[cfg(all(test, windows))]
fn recognize_slot_candidates(
    path: &Path,
    slots: usize,
    language: Option<&str>,
) -> Result<Vec<Vec<String>>, String> {
    if !(1..=4).contains(&slots) {
        return Err("Indiquez entre une et quatre récompenses visibles.".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "Impossible d’ouvrir la capture.".to_owned())?;
    recognize_image_candidates(&bytes, slots, language)
}

pub(crate) fn recognize_image_candidates(
    bytes: &[u8], slots: usize, language: Option<&str>,
) -> Result<Vec<Vec<String>>, String> {
    if !(1..=4).contains(&slots) {
        return Err("Indiquez entre une et quatre récompenses visibles.".into());
    }
    if language.is_some_and(|tag| !matches!(tag, "fr-FR" | "en-US")) {
        return Err("Choisis le français ou l’anglais pour cette capture.".into());
    }
    validate_image(bytes)?;
    #[cfg(windows)]
    return native::recognize_bytes(bytes, slots, language);
    #[cfg(not(windows))]
    Err("La reconnaissance locale des captures est disponible sous Windows.".into())
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires Windows OCR language resources; run explicitly on the desktop"]
fn blank_frame_has_no_reward_candidates() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("blank.bmp");
    let (width, height) = (640_u32, 360_u32);
    let image_bytes = width * height * 3;
    let mut image = Vec::new();
    image.extend(b"BM");
    image.extend((54 + image_bytes).to_le_bytes());
    image.extend(0_u32.to_le_bytes());
    image.extend(54_u32.to_le_bytes());
    image.extend(40_u32.to_le_bytes());
    image.extend(width.to_le_bytes());
    image.extend(height.to_le_bytes());
    image.extend(1_u16.to_le_bytes());
    image.extend(24_u16.to_le_bytes());
    image.resize(54 + image_bytes as usize, 0);
    std::fs::write(&path, image).unwrap();
    let slots = recognize_slot_candidates(&path, 4, None).unwrap();
    assert_eq!(slots, vec![Vec::<String>::new(); 4]);
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires Windows OCR language resources; run explicitly on the desktop"]
fn reads_synthetic_french_and_english_reward_screens() {
    use serde_json::json;
    use wfhelper_rust::{relics::Catalog, reward_match::RewardIndex};

    let directory = tempfile::tempdir().unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/reward-scan-e2e/make-synthetic-screens.ps1");
    let generated = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-File"])
        .arg(script)
        .arg("-OutDir")
        .arg(directory.path())
        .arg("-TauriLanguages")
        .output()
        .unwrap();
    assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
    let catalog = Catalog::parse(&json!([
        {"uniqueName":"/Lotus/Test/Relic","name":"Lith X1 Intact","rewards":[
            {"chance":25,"item":{"name":"Rhino Prime Blueprint","uniqueName":"/Lotus/Test/Rhino"}},
            {"chance":25,"item":{"name":"Mag Prime Blueprint","uniqueName":"/Lotus/Test/Mag"}}
        ]}
    ])).unwrap();
    let index = RewardIndex::with_names(&catalog, |id| {
        if id == "/Lotus/Test/Rhino" { "Schéma de Rhino Prime" } else { "Schéma de Mag Prime" }
    });
    for (language, name) in [("fr-FR", "synthetic-fr.png"), ("en-US", "synthetic-en.png")] {
        let slots = recognize_slot_candidates(&directory.path().join(name), 4, Some(language)).unwrap();
        let ids = slots.iter().map(|slot| {
            crate::reward_capture::resolve_slot(&index, slot).and_then(|item| item.item_id.as_deref())
        }).collect::<Vec<_>>();
        assert_eq!(ids, [Some("/Lotus/Test/Rhino"), Some("/Lotus/Test/Mag"), None, None], "{language}: {slots:?}");
        let auto = recognize_slot_candidates(&directory.path().join(name), 4, None).unwrap();
        let auto_ids = auto.iter().map(|slot| {
            crate::reward_capture::resolve_slot(&index, slot).and_then(|item| item.item_id.as_deref())
        }).collect::<Vec<_>>();
        assert_eq!(auto_ids, ids, "automatic {language}: {auto:?}");
    }
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires Windows OCR language resources; run explicitly on the desktop"]
fn replays_public_electron_reward_captures_in_slot_order() {
    use serde_json::{json, Value};
    use wfhelper_rust::{relics::Catalog, reward_match::RewardIndex};

    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/reward-scan-e2e/fixtures/public");
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(directory.join("manifest.json")).unwrap(),
    ).unwrap();
    let fixtures = manifest["fixtures"].as_array().unwrap();
    assert_eq!(fixtures.len(), 4);
    let catalogue_entry = |title| match title {
        "Khora Prime Systems Blueprint" => (title, "/Lotus/Types/Recipes/WarframeRecipes/KhoraPrimeSystemsBlueprint"),
        "Fang Prime Handle" => (title, "/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeFangHandle"),
        "Xaku Prime Chassis Blueprint" => (title, "/Lotus/Types/Recipes/WarframeRecipes/XakuPrimeChassisBlueprint"),
        "Bronco Prime Receiver" => (title, "/Lotus/Types/Recipes/Weapons/WeaponParts/BroncoPrimeReceiver"),
        "Paris Prime Lower Limb" => (title, "/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeBowLowerLimb"),
        "Vadarya Prime Barrel" => (title, "/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeLightningGunBarrel"),
        "2 X Forma Blueprint" => ("2X Forma Blueprint", crate::FORMA_BLUEPRINT),
        "Okina Prime Handle" => (title, "/Lotus/Types/Recipes/Weapons/WeaponParts/OkinaPrimeHandle"),
        "Velox Prime Barrel" => (title, "/Lotus/Types/Recipes/Weapons/WeaponParts/VeloxPrimeBarrel"),
        "Caliban Prime Blueprint" => (title, "/Lotus/Types/Recipes/WarframeRecipes/CalibanPrimeBlueprint"),
        "Grendel Prime Blueprint" => (title, "/Lotus/Types/Recipes/WarframeRecipes/GrendelPrimeBlueprint"),
        _ => panic!("No catalogue entry for {title}"),
    };
    let rows = fixtures.iter().enumerate().map(|(index, fixture)| {
        let rewards = fixture["expected"].as_array().unwrap().iter().map(|entry| {
            let (name, id) = catalogue_entry(entry.as_str().unwrap());
            json!({"chance": 25, "item": {"name": name, "uniqueName": id}})
        }).collect::<Vec<_>>();
        json!({"uniqueName": format!("/Lotus/Test/Relic{index}"), "name": format!("Lith X{index} Intact"), "rewards": rewards})
    }).collect::<Vec<_>>();
    let catalog = Catalog::parse(&Value::Array(rows)).unwrap();
    let index = RewardIndex::from_catalog(&catalog);
    let mut failures = Vec::new();
    for fixture in fixtures {
        let file = fixture["file"].as_str().unwrap();
        let expected = fixture["expected"].as_array().unwrap();
        let candidates = recognize_slot_candidates(&directory.join(file), expected.len(), None)
            .unwrap_or_else(|error| panic!("{file}: {error}"));
        let actual = candidates.iter().map(|slot| {
            crate::reward_capture::resolve_saved_slot(&index, slot)
                .and_then(|reward| Some((reward.name.as_str(), reward.item_id.as_deref()?)))
        }).collect::<Vec<_>>();
        let rewards = expected.iter().map(|entry| Some(catalogue_entry(entry.as_str().unwrap()))).collect::<Vec<_>>();
        if actual != rewards {
            failures.push(format!("{file}: expected {rewards:?}, got {actual:?}; OCR {candidates:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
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

#[cfg(windows)]
pub(crate) fn recognize_picker_era(
    bytes: &[u8],
    deadline: std::time::Instant,
) -> Result<Option<&'static str>, String> {
    if std::time::Instant::now() >= deadline {
        return Ok(None);
    }
    native::with_decoder(bytes, |decoder, engine, width, height| {
        native::read_picker_era(decoder, engine, width, height, deadline)
    })
}

#[cfg(windows)]
mod native {
    #[cfg(test)]
    use super::{recognize_slot_candidates, Path};
    use std::time::Instant;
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
    // Ratios of the whole frame from services/rewardScannerSupport.ts in WFHelper 2.1.1.
    const PICKER_FILTER: (f64, f64, f64, f64) = (0.02, 0.085, 0.19, 0.058);
    const PICKER_TILES: [f64; 5] = [0.02, 0.2, 0.38, 0.56, 0.74];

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

    fn engine(preferred: Option<&str>) -> Result<OcrEngine, String> {
        if let Some(tag) = preferred {
            return Language::CreateLanguage(&HSTRING::from(tag))
                .and_then(|language| OcrEngine::TryCreateFromLanguage(&language))
                .map_err(|_| format!("La reconnaissance Windows {tag} est indisponible sur ce poste."));
        }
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

    fn picker_words(text: &str) -> Vec<String> {
        text.split(|ch: char| !ch.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(|word| word.to_ascii_lowercase().replace(['é', 'É', 'è', 'È'], "e"))
            .collect()
    }

    fn era_word(word: &str) -> Option<&'static str> {
        match word {
            "lith" => Some("Lith"),
            "meso" => Some("Meso"),
            "neo" => Some("Neo"),
            "axi" => Some("Axi"),
            "requiem" => Some("Requiem"),
            "omnia" => Some("Omnia"),
            _ => None,
        }
    }

    fn choose_filter_era(readings: &[&str]) -> Result<Option<&'static str>, ()> {
        let mut observed = None;
        for text in readings {
            let mut recognized = false;
            let mut unrelated = false;
            for word in picker_words(text) {
                let era = match word.as_str() {
                    "all" | "a11" | "aii" | "al1" | "a1l" | "ali" | "ail" | "ai1" | "a1i"
                    | "toutes" => Some("Omnia"),
                    "relic" | "relics" | "relique" | "reliques" => continue,
                    word => era_word(word),
                };
                let Some(era) = era else {
                    unrelated = true;
                    continue;
                };
                if observed.is_some_and(|previous| previous != era) {
                    return Err(());
                }
                recognized = true;
                observed = Some(era);
            }
            if recognized && unrelated {
                return Err(());
            }
        }
        Ok(observed)
    }

    fn choose_tile_era(tiles: &[&str]) -> Option<&'static str> {
        let mut matched_era = None;
        let mut first_code = None;
        let mut confirmed = false;
        for (crop, text) in tiles.iter().enumerate() {
            let words = picker_words(text);
            for fields in words.windows(3) {
                let [a, b, c] = fields else { unreachable!() };
                let (era, code) = if a == "relique" {
                    (b.as_str(), c.as_str())
                } else if c == "relic" {
                    (a.as_str(), b.as_str())
                } else {
                    continue;
                };
                let Some(era) = era_word(era) else { continue };
                let valid_code = if era == "Requiem" {
                    matches!(code, "i" | "ii" | "iii" | "iv")
                } else {
                    let code = code.as_bytes();
                    (2..=4).contains(&code.len())
                        && code[0].is_ascii_lowercase()
                        && code[1..].iter().all(u8::is_ascii_digit)
                };
                if !valid_code {
                    continue;
                }
                if matched_era.is_some_and(|previous| previous != era) {
                    return None;
                }
                matched_era = Some(era);
                let (original, first_crop) =
                    first_code.get_or_insert_with(|| (code.to_owned(), crop));
                confirmed |= original != code && *first_crop != crop;
            }
        }
        if confirmed {
            matched_era
        } else {
            None
        }
    }

    pub(super) fn read_picker_era(
        decoder: &BitmapDecoder,
        engine: &OcrEngine,
        width: u32,
        height: u32,
        deadline: Instant,
    ) -> Result<Option<&'static str>, String> {
        let limit = win(OcrEngine::MaxImageDimension(), "Lecture de la limite OCR")?;
        let scale = (3840.0 / f64::from(width)).clamp(1.0, 3.0);
        let (w, h) = (
            (f64::from(width) * scale).round() as u32,
            (f64::from(height) * scale).round() as u32,
        );
        let read = |(x, y, dw, dh): (f64, f64, f64, f64), mode| {
            if Instant::now() >= deadline {
                return Ok(None);
            }
            let bounds = BitmapBounds {
                X: (f64::from(w) * x).floor() as u32,
                Y: (f64::from(h) * y).floor() as u32,
                Width: (f64::from(w) * dw).floor().max(24.0) as u32,
                Height: (f64::from(h) * dh).floor().max(24.0) as u32,
            };
            if bounds.Width > limit || bounds.Height > limit {
                return Ok(None);
            }
            read_title(engine, &crop_title(decoder, bounds, w, h, mode)?)
        };
        let filter = [
            read(PICKER_FILTER, Preprocess::Raw)?,
            read(PICKER_FILTER, Preprocess::Contrast)?,
        ];
        let filter = filter
            .iter()
            .filter_map(Option::as_deref)
            .collect::<Vec<_>>();
        match choose_filter_era(&filter) {
            Ok(None) => {}
            Ok(era) if Instant::now() < deadline => return Ok(era),
            _ => return Ok(None),
        }
        let mut tiles = Vec::new();
        for x in PICKER_TILES {
            if let Some(text) = read((x, 0.5, 0.18, 0.42), Preprocess::Raw)? {
                tiles.push(text);
            }
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        Ok(choose_tile_era(
            &tiles.iter().map(String::as_str).collect::<Vec<_>>(),
        ))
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

    fn automatic_fallbacks(primary: Option<&str>) -> impl Iterator<Item = &'static str> + '_ {
        ["fr-FR", "en-US"].into_iter().filter(move |tag| {
            !primary.is_some_and(|primary| primary.eq_ignore_ascii_case(tag))
        })
    }

    pub(super) fn recognize_bytes(bytes: &[u8], slots: usize, language: Option<&str>) -> Result<Vec<Vec<String>>, String> {
        decode_in_language(bytes, language, |decoder, primary, width, height| {
            let mut candidates = read_layout(decoder, primary, width, height, slots, None)?;
            if language.is_some() {
                return Ok(candidates);
            }
            let primary_tag = primary.RecognizerLanguage()
                .and_then(|language| language.LanguageTag())
                .map(|tag| tag.to_string_lossy());
            for tag in automatic_fallbacks(primary_tag.as_deref().ok()) {
                let Ok(extra) = engine(Some(tag))
                    .and_then(|reader| read_layout(decoder, &reader, width, height, slots, None))
                else {
                    continue;
                };
                for (slot, titles) in candidates.iter_mut().zip(extra) {
                    for title in titles {
                        if !slot.contains(&title) {
                            slot.push(title);
                        }
                    }
                }
            }
            Ok(candidates)
        })
    }

    pub(super) fn with_decoder<T>(
        bytes: &[u8],
        read: impl FnOnce(&BitmapDecoder, &OcrEngine, u32, u32) -> Result<T, String>,
    ) -> Result<T, String> {
        decode_in_language(bytes, None, read)
    }

    fn decode_in_language<T>(
        bytes: &[u8],
        language: Option<&str>,
        read: impl FnOnce(&BitmapDecoder, &OcrEngine, u32, u32) -> Result<T, String>,
    ) -> Result<T, String> {
        // SAFETY: called from a worker thread and paired with the apartment guard.
        win(
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) },
            "Initialisation de l’OCR",
        )?;
        let _apartment = Apartment;
        let engine = engine(language)?;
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

        fn choose_picker_era(filter: &[&str], tiles: &[&str]) -> Option<&'static str> {
            choose_filter_era(filter)
                .ok()?
                .or_else(|| choose_tile_era(tiles))
        }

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
            assert!(recognize_slot_candidates(Path::new("unused.png"), 0, None)
                .unwrap_err()
                .contains("quatre"));
        }

        #[test]
        fn automatic_ocr_skips_only_the_language_already_used() {
            assert_eq!(automatic_fallbacks(Some("en-us")).collect::<Vec<_>>(), ["fr-FR"]);
            assert_eq!(automatic_fallbacks(Some("fr-FR")).collect::<Vec<_>>(), ["en-US"]);
            assert_eq!(automatic_fallbacks(Some("de-DE")).collect::<Vec<_>>(), ["fr-FR", "en-US"]);
        }

        #[test]
        fn picker_filter_overrides_lith_first_tiles_only_when_it_is_unambiguous() {
            assert_eq!(
                choose_picker_era(&["ALL", "A11"], &["Lith A1 Relic", "Lith A2 Relic"]),
                Some("Omnia")
            );
            assert_eq!(choose_picker_era(&["TOUTES"], &[]), Some("Omnia"));
            assert_eq!(
                choose_picker_era(&["AXI FISSURE"], &["Axi A1 Relic", "Axi A2 Relic"]),
                None
            );
            assert_eq!(
                choose_picker_era(&["AXI", "MESO"], &["Meso A1 Relic", "Meso A2 Relic"]),
                None
            );
            assert_eq!(
                choose_picker_era(&["LITH MESO"], &["Meso A1 Relic", "Meso A2 Relic"]),
                None
            );
        }

        #[test]
        fn tile_fallback_requires_distinct_exact_labels_and_rejects_conflicting_eras() {
            assert_eq!(
                choose_picker_era(&[], &["Lith A1 Relic Lith A2 Relic"]),
                None
            );
            assert_eq!(
                choose_picker_era(&[""], &["Relique Méso V6", "Meso A2 Relic"]),
                Some("Meso")
            );
            assert_eq!(
                choose_picker_era(&[], &["Lith A1 Relic", "Lith A1 Relic"]),
                None
            );
            assert_eq!(
                choose_picker_era(&[], &["Requiem IV Relic", "Requiem II Relic"]),
                Some("Requiem")
            );
            assert_eq!(
                choose_picker_era(&[], &["Axi Fissure 14m", "Axi Fissure 8m"]),
                None
            );
            assert_eq!(
                choose_picker_era(&[], &["Lith V6 Relic", "Meso A2 Relic", "Meso A3 Relic"]),
                None
            );
        }
    }
}
