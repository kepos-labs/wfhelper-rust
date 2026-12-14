//! Local OCR of relic picker labels and reward titles from in-memory frames or a selected image.
#[cfg(all(test, windows))]
use std::path::Path;

const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;

#[cfg(windows)]
static PREFERRED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[tauri::command]
pub(crate) fn reward_ocr_priority(language: Option<String>) -> Result<(), String> {
    let preference = match language.as_deref() {
        None => 0u8,
        Some("fr-FR") => 1,
        Some("en-US") => 2,
        _ => return Err("Langue OCR non prise en charge.".into()),
    };
    #[cfg(windows)]
    PREFERRED.store(preference, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(windows))]
    let _ = preference;
    Ok(())
}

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
        let bytes = std::fs::read(directory.path().join(name)).unwrap();
        native::with_decoder(&bytes, |_, primary, _, _| {
            let engines = native::prioritized_engines(primary, if language == "fr-FR" { 1 } else { 2 });
            let tags: Vec<_> = engines.iter().map(|engine| {
                engine.RecognizerLanguage().unwrap().LanguageTag().unwrap().to_string_lossy()
            }).collect();
            assert!(tags[0].to_ascii_lowercase().starts_with(&language[..2]), "{tags:?}");
            assert!(tags.iter().any(|tag| tag.starts_with(if language == "fr-FR" { "en" } else { "fr" })));
            Ok(())
        }).unwrap();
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

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires locally captured reward frames"]
fn card_borders_distinguish_solo_and_squad_without_relying_on_titles() {
    let path = std::env::var_os("WFHELPER_REPLAY_BORDER_MANIFEST").expect("border manifest");
    let fixtures: Vec<(std::path::PathBuf, Option<usize>)> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert!(!fixtures.is_empty());
    for (file, count) in fixtures {
        let bytes = std::fs::read(&file).unwrap();
        let (_, actual) = recognize_live_layouts(&bytes, std::time::Instant::now()
            + std::time::Duration::from_secs(8)).unwrap();
        assert_eq!(actual.map(|cards| cards.count), count, "{}", file.display());
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires a local reward BMP and Windows OCR"]
fn replays_local_squad_capture() {
    let path = std::env::var_os("WFHELPER_REPLAY_REWARD_FRAME").expect("local screenshot path");
    let bytes = std::fs::read(path).unwrap();
    let (layouts, _) = recognize_live_layouts(
        &bytes,
        std::time::Instant::now() + std::time::Duration::from_secs(8),
    )
    .unwrap();
    let catalog_path = std::env::var_os("WFHELPER_REPLAY_REWARD_CATALOG").expect("local catalogue path");
    let catalog = wfhelper_rust::relics::Catalog::parse(
        &serde_json::from_slice(&std::fs::read(catalog_path).unwrap()).unwrap(),
    )
    .unwrap();
    let index = crate::reward_capture::reward_index(&catalog);
    let names_and_ids: Vec<_> = layouts[0]
        .iter()
        .map(|slot| {
            let item = crate::reward_capture::resolve_slot(&index, slot)?;
            Some((item.name.as_str(), item.item_id.as_deref()?))
        })
        .collect();
    let expected = [
        ("Paris Prime - Corde", "/Lotus/Types/Recipes/Weapons/WeaponParts/PrimeBowString"),
        ("Steflos Prime - Crosse", "/Lotus/Types/Recipes/Weapons/WeaponParts/SteflosPrimeStock"),
        ("Bronco Prime - Culasse", "/Lotus/Types/Recipes/Weapons/WeaponParts/BroncoPrimeReceiver"),
        ("Acceltra Prime (Schéma)", "/Lotus/Types/Recipes/Weapons/AcceltraPrimeBlueprint"),
    ];
    assert_eq!(names_and_ids, expected.map(Some));
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires the versioned relic catalogue, local gameplay frames and Windows OCR"]
fn measures_live_reward_corpus() {
    use std::{path::PathBuf, time::{Duration, Instant}};

    let catalogue = std::env::var_os("WFHELPER_REPLAY_REWARD_CATALOG").expect("local catalogue path");
    let data: serde_json::Value = serde_json::from_slice(&std::fs::read(catalogue).unwrap()).unwrap();
    let catalog = wfhelper_rust::relics::Catalog::parse(&data).unwrap();
    let names = data.get("languages").map(|_| crate::catalog_apply::Names::new(&data).unwrap());
    let index = crate::reward_capture::localized_index(&catalog, names.as_ref());
    let manifest = PathBuf::from(
        std::env::var_os("WFHELPER_REPLAY_REWARD_MANIFEST").expect("corpus manifest path"),
    );
    #[derive(serde::Deserialize)]
    struct Fixture {
        file: PathBuf,
        expected: Vec<Option<String>>,
        #[serde(default)]
        recovered_columns: Vec<usize>,
        #[serde(default)]
        expected_centers: Vec<i32>,
        #[serde(default)]
        frame_size: Option<(i32, i32)>,
        #[serde(default)]
        card_bottom: Option<i32>,
    }
    let fixtures: Vec<Fixture> =
        serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    assert!(!fixtures.is_empty(), "the live OCR corpus is empty");
    let (mut exact, mut total, mut screens, mut unknown, mut wrong, mut false_positives) =
        (0, 0, 0, 0, 0, 0);
    let (mut retried, mut recovered) = (0, 0);
    let mut timings = Vec::with_capacity(fixtures.len());
    for fixture in &fixtures {
        let started = Instant::now();
        let file = manifest.parent().unwrap().join(&fixture.file);
        let bytes = std::fs::read(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let deadline = started + Duration::from_secs(8);
        let (mut readings, mut borders) = recognize_live_layouts(&bytes, deadline).unwrap();
        if !fixture.expected_centers.is_empty() {
            let cards = borders.expect("expected measured card row");
            let rects = cards.rectangles.expect("expected measured card edges");
            assert_eq!(cards.count, fixture.expected_centers.len());
            for (rect, &expected) in rects.iter().zip(&fixture.expected_centers) {
                let actual = ((rect.left + rect.right) / 2) as i32;
                // Thin bars, reflections and resampling can move a fitted edge.
                let tolerance = ((rect.right - rect.left) / 20).max(3);
                assert!(actual.abs_diff(expected) <= tolerance,
                    "{}: measured center {actual}, expected {expected}", file.display());
            }
        }
        if borders.is_some() && readings[0].iter().all(|slot| {
            crate::reward_capture::resolve_live_slot(&index, slot).is_none()
        }) {
            (readings, borders) = recognize_layouts(&bytes, deadline, false, None).unwrap();
        }
        let mut layouts: Vec<Vec<Option<&str>>> = readings.iter().map(|layout| {
            layout.iter().map(|slot| {
                crate::reward_capture::resolve_live_slot(&index, slot)
                    .and_then(|item| item.item_id.as_deref())
            }).collect()
        }).collect();
        let evidence: Vec<_> = layouts.iter().zip(&readings).map(|(layout, raw)| {
            (layout.len(), layout.iter().flatten().count(), raw.iter().all(|slot| !slot.is_empty()))
        }).collect();
        let selected = borders.map(|_| 0).or_else(|| crate::reward_live::select_reward_layout(&evidence));
        if selected.is_none() { assert!(fixture.recovered_columns.is_empty(), "{}", file.display()); }
        if let Some(selected) = selected {
            let missing: Vec<_> = layouts[selected].iter().enumerate()
                .filter_map(|(column, id)| id.is_none().then_some(column))
                .collect();
            retry_reward_titles(&bytes, &mut readings[selected], &missing, borders, deadline).unwrap();
            retried += missing.len();
            let mut recovered_here = Vec::new();
            for column in missing {
                let id = crate::reward_capture::resolve_live_slot(&index, &readings[selected][column])
                    .and_then(|item| item.item_id.as_deref());
                if id.is_some() { recovered_here.push(column + 1); }
                recovered += usize::from(id.is_some());
                layouts[selected][column] = id;
            }
            if !fixture.recovered_columns.is_empty() {
                assert_eq!(recovered_here, fixture.recovered_columns, "{}", file.display());
            }
        }
        let actual = selected.filter(|&index| layouts[index].iter().any(Option::is_some))
            .map_or(&[][..], |index| &layouts[index]);
        if let (Some(size), Some(bottom), Some(chosen)) = (fixture.frame_size, fixture.card_bottom, selected) {
            let (centers, top) = reward_slot_alignment(size, layouts[chosen].len(), borders);
            assert_eq!(centers.len(), fixture.expected_centers.len(), "{}", file.display());
            for (center, expected) in centers.iter().zip(&fixture.expected_centers) {
                assert!(center.abs_diff(*expected) <= (size.1 / 80) as u32, "{}: misplaced overlay", file.display());
            }
            assert!(top > bottom && top < bottom + size.1 / 8, "{}: overlay top {top}, bottom {bottom}", file.display());
        }
        let expected = fixture.expected.iter().map(Option::as_deref).collect::<Vec<_>>();
        let elapsed = started.elapsed().as_millis();
        timings.push(elapsed);
        println!("{}: {elapsed}ms, expected {expected:?}, selected {actual:?}", fixture.file.display());
        if actual != expected {
            println!("  borders {borders:?}; layout evidence {evidence:?}; OCR {readings:?}");
        } else {
            screens += 1;
        }
        for column in 0..actual.len().max(expected.len()) {
            match (expected.get(column).copied().flatten(), actual.get(column).copied().flatten()) {
                (Some(expected), Some(actual)) => {
                    total += 1;
                    if expected == actual { exact += 1; } else { wrong += 1; }
                }
                (Some(_), None) => { total += 1; unknown += 1; }
                (None, Some(_)) => false_positives += 1,
                (None, None) => {}
            }
        }
    }
    timings.sort_unstable();
    let percentile = |p: usize| timings[(timings.len() * p).div_ceil(100) - 1];
    println!("OCR replay ms: p50={} p95={}", percentile(50), percentile(95));
    println!("Exact cards {exact}/{total}; exact screens {screens}/{}; unknown {unknown}; wrong columns or IDs {wrong}; false positives {false_positives}", fixtures.len());
    println!("Targeted OCR retries: {recovered}/{retried} columns recovered");
    assert_eq!(screens, fixtures.len(), "live OCR corpus contains regressions");
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub(crate) struct CardRect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(crate) struct CardGeometry {
    pub count: usize,
    /// Relative to the reference interface on the centered 16:9 canvas.
    pub scale: f64,
    pub rectangles: Option<[CardRect; 4]>,
}

#[cfg(all(windows, test))]
pub(crate) fn recognize_live_layouts(
    bytes: &[u8],
    deadline: std::time::Instant,
) -> Result<(Vec<Vec<Vec<String>>>, Option<CardGeometry>), String> {
    recognize_layouts(bytes, deadline, true, None)
}

#[cfg(windows)]
pub(crate) fn recognize_layouts(
    bytes: &[u8],
    deadline: std::time::Instant,
    use_borders: bool,
    manual_scale: Option<f64>,
) -> Result<(Vec<Vec<Vec<String>>>, Option<CardGeometry>), String> {
    native::with_decoder(bytes, |decoder, engine, width, height| {
        let count = if use_borders { native::count_card_borders(decoder, width, height, manual_scale)? } else { None };
        let engines = native::automatic_engines(engine);
        let counts: Vec<_> = count.map_or_else(|| (1..=4).rev().collect(), |cards| vec![cards.count]);
        let layouts = counts.into_iter()
            .map(|slots| {
                if std::time::Instant::now() >= deadline {
                    return Err("Délai de reconnaissance dépassé.".into());
                }
                let geometry = count.or_else(|| manual_scale.map(|scale| CardGeometry {
                    count: slots, scale, rectangles: None,
                }));
                native::read_layout(decoder, &engines, width, height, slots, geometry, Some(deadline))
            }).collect::<Result<_, _>>()?;
        Ok((layouts, count))
    })
}

/// Re-read only unresolved columns of an already selected reward layout.
#[cfg(windows)]
pub(crate) fn retry_reward_titles(
    bytes: &[u8],
    readings: &mut [Vec<String>],
    missing: &[usize],
    geometry: Option<CardGeometry>,
    deadline: std::time::Instant,
) -> Result<(), String> {
    use std::time::{Duration, Instant};

    let deadline = deadline.min(Instant::now() + Duration::from_millis(300));
    if missing.is_empty() || Instant::now() >= deadline {
        return Ok(());
    }
    native::with_decoder(bytes, |decoder, engine, width, height| {
        let engines = native::automatic_engines(engine);
        native::retry_titles(decoder, &engines, width, height, readings, missing, geometry, deadline)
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
pub(crate) fn reward_slot_alignment(
    size: (i32, i32), slots: usize, geometry: Option<CardGeometry>,
) -> (Vec<i32>, i32) {
    if let Some(cards) = geometry {
        if let Some(rectangles) = cards.rectangles {
            let rectangles = &rectangles[..slots];
            let canvas_height = f64::from(size.1).min(f64::from(size.0) * 9.0 / 16.0);
            let gutter = (0.047 * canvas_height * cards.scale).round() as i32;
            return (
                rectangles.iter().map(|rect| ((rect.left + rect.right) / 2) as i32).collect(),
                rectangles.iter().map(|rect| rect.bottom as i32).max().unwrap_or_default() + gutter,
            );
        }
    }
    native::reward_slot_alignment(size, slots, geometry.map_or(1.0, |cards| cards.scale))
}

#[cfg(all(test, windows))]
mod sauvola;
#[cfg(all(test, windows))]
mod contrast_lab;

#[cfg(windows)]
mod native {
    use super::{CardGeometry, CardRect};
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
        Media::Ocr::{OcrEngine, OcrResult},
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
        #[cfg(test)]
        Sauvola,
        #[cfg(test)]
        Local,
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

    pub(super) fn count_card_borders(
        decoder: &BitmapDecoder,
        width: u32,
        height: u32,
        manual_scale: Option<f64>,
    ) -> Result<Option<CardGeometry>, String> {
        let (width, height) = (f64::from(width), f64::from(height));
        let canvas_width = width.min(height * 16.0 / 9.0);
        let canvas_height = height.min(width * 9.0 / 16.0);
        let left = (width - canvas_width) / 2.0;
        let top = (height - canvas_height) / 2.0;
        let band_top = (top + 0.195 * canvas_height).floor() as u32;
        let band_end = (top + 0.478 * canvas_height).ceil() as u32;
        let transform = win(BitmapTransform::new(), "Préparation des bordures")?;
        win(transform.SetBounds(BitmapBounds {
            X: 0, Y: band_top, Width: width as u32, Height: band_end - band_top,
        }), "Découpage des bordures")?;
        let pixels = win(decoder.GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        ).and_then(|op| op.get()).and_then(|provider| provider.DetachPixelData()), "Lecture des bordures")?;
        let stride = width as usize * 4;
        let distance = |a: usize, b: usize| {
            (0..3).map(|i| u16::from(pixels[a + i].abs_diff(pixels[b + i]))).sum::<u16>()
        };
        let offset = (0.0042 * canvas_height).round().max(1.0) as usize;
        let band_height = (band_end - band_top) as usize;
        if pixels.len() != stride * band_height || band_height <= offset * 2 {
            return Ok(None);
        }
        // Every bar must stand out from the pixels above and below it on the same row.
        // Sample both halves while avoiding the selector diamond in the middle.
        const PROBES: [[f64; 7]; 2] = [
            [0.08, 0.12, 0.17, 0.22, 0.27, 0.32, 0.37],
            [0.63, 0.68, 0.73, 0.78, 0.83, 0.88, 0.92],
        ];
        let row_at = |row: usize| (f64::from(band_top) + row as f64 - top) / canvas_height;
        let has_row = |row: usize, columns: &[f64], scale: f64| {
            columns.iter().all(|&column| PROBES.iter().all(|half| {
                half.iter().filter(|&&fraction| {
                    let x = (left + scale_about_center(column + CARD_WIDTH * fraction, scale) * canvas_width)
                        .round() as usize;
                    let pixel = row * stride + x * 4;
                    distance(pixel, pixel - offset * stride) >= 52
                        && distance(pixel, pixel + offset * stride) >= 52
                }).count() >= 6
            }))
        };
        let mut geometry = if let Some(scale) = manual_scale {
            let expected = scale_about_center(0.443, scale);
            let Some((index, _)) = CARD_LEFTS.iter().enumerate().rev().find(|(_, columns)| {
                (offset..band_height - offset).any(|row| {
                    (row_at(row) - expected).abs() <= 0.008 && has_row(row, columns, scale)
                })
            }) else { return Ok(None) };
            CardGeometry { count: index + 1, scale, rectangles: None }
        } else {
            let nominal = CARD_LEFTS.iter().enumerate().rev().find_map(|(index, columns)| {
                (offset..band_height - offset).any(|row| (0.427..=0.455).contains(&row_at(row)) && has_row(row, columns, 1.0))
                    .then_some(CardGeometry { count: index + 1, scale: 1.0, rectangles: None })
            });
            let mut best = None;
            for (index, columns) in CARD_LEFTS.iter().enumerate().rev() {
                let count = index + 1;
                let mut rows = (offset..band_height - offset).filter_map(|row| {
                    let scale = (0.5 - row_at(row)) / 0.057;
                    ((0.60..=1.04).contains(&scale) && has_row(row, columns, scale.min(1.0)))
                        .then_some((row, scale.min(1.0)))
                }).peekable();
                while let Some((mut row, first)) = rows.next() {
                    let mut last = first;
                    let mut run = 1;
                    while rows.peek().is_some_and(|&(next, _)| next == row + 1) {
                        (row, last) = rows.next().unwrap();
                        run += 1;
                    }
                    if run >= 2 && best.is_none_or(|(length, _)| run > length) {
                        let scale = (first + last) / 2.0;
                        let scale = if scale >= 0.977 { 1.0 } else { scale };
                        best = Some((run, CardGeometry { count, scale, rectangles: None }));
                    }
                }
                if best.is_some() { break; }
            }
            let estimated = best.map(|(_, geometry)| geometry);
            let Some(geometry) = (match (nominal, estimated) {
                (Some(reference), Some(fitted)) if reference.count > fitted.count
                    || (reference.count == fitted.count && fitted.scale >= 0.955) => Some(reference),
                (_, Some(fitted)) => Some(fitted),
                (reference, None) => reference,
            }) else { return Ok(None) };
            geometry
        };
        let columns = CARD_LEFTS[geometry.count - 1];
        let expected_bottom = scale_about_center(0.443, geometry.scale);
        let card_width = CARD_WIDTH * canvas_width * geometry.scale;
        let edge_radius = (0.15 * card_width).round().max(4.0) as usize;
        let step = (card_width / 150.0).round().max(1.0) as usize;
        let has_bar_pixel = |x: usize, row: usize| {
            let pixel = row * stride + x * 4;
            distance(pixel, pixel - offset * stride) >= 52 && distance(pixel, pixel + offset * stride) >= 52
        };
        let mut strongest = None;
        for row in (offset..band_height - offset)
            .filter(|&row| (row_at(row) - expected_bottom).abs() <= 0.009)
        {
            let mut measured = [CardRect::default(); 4];
            let mut weakest = i32::MAX;
            let mut total = 0;
            for (index, &column) in columns.iter().enumerate() {
                let edge = |reference: f64, entering: bool| {
                    let seed = (left + scale_about_center(reference, geometry.scale) * canvas_width)
                        .round() as usize;
                    (seed - edge_radius..=seed + edge_radius).map(|x| {
                        let count = |right: bool| {
                            (1..=12).filter(|&probe| {
                                let delta = probe * step;
                                has_bar_pixel(if right { x + delta } else { x - delta }, row)
                            }).count() as i32
                        };
                        let inside = count(entering);
                        let score = inside - count(!entering);
                        (score, inside, usize::MAX - x.abs_diff(seed), x)
                    }).max().unwrap_or_default()
                };
                let (left_score, _, _, x1) = edge(column, true);
                let (right_score, _, _, x2) = edge(column + CARD_WIDTH, false);
                weakest = weakest.min(left_score).min(right_score);
                total += left_score + right_score;
                measured[index] = CardRect { left: x1 as u32, right: x2 as u32,
                    top: 0, bottom: band_top + row as u32 };
            }
            let rectangles = &measured[..geometry.count];
            if weakest < 4
                || !rectangles.iter().all(|rect| {
                    rect.right > rect.left && (0.80..=1.15).contains(&(f64::from(rect.right - rect.left) / card_width))
                })
                || !rectangles.windows(2).all(|pair| pair[0].right < pair[1].left)
            { continue; }
            let score = (weakest, total);
            if strongest.as_ref().is_none_or(|(best, _)| score > *best) {
                strongest = Some((score, measured));
            }
        }
        if let Some((_, mut rectangles)) = strongest {
            // The UI uses equal-width cards. A partly occluded bar can make
            // one end look inset; estimate that end from the measured peers.
            let count = geometry.count;
            let mut widths: Vec<_> = rectangles[..count].iter().map(|r| r.right - r.left).collect();
            widths.sort_unstable();
            let width = widths[count / 2];
            if count >= 3 {
                for (rect, &column) in rectangles[..count].iter_mut().zip(columns) {
                    if (rect.right - rect.left) * 100 >= width * 94 { continue; }
                    let anchor = (left + scale_about_center(column, geometry.scale) * canvas_width).round() as u32;
                    let anchor_right = anchor + card_width.round() as u32;
                    if rect.left.abs_diff(anchor) <= rect.right.abs_diff(anchor_right) {
                        rect.right = rect.left + width;
                    } else {
                        rect.left = rect.right.saturating_sub(width);
                    }
                }
            }
            for rect in &mut rectangles[..geometry.count] {
                let top_row = scale_about_center(0.207, geometry.scale);
                let start = (top + (top_row - 0.014) * canvas_height).round() as usize;
                let end = (top + (top_row + 0.028) * canvas_height).round() as usize;
                let band = band_top as usize;
                let offset = (offset / 3).max(1);
                // Measure the horizontal frame edge above the artwork. Some
                // themes have no usable top stroke, so retain the calibrated height.
                let edge = (start.max(band + offset)..=end).filter_map(|y| {
                    let row = y - band;
                    let score = (1..=12).filter(|&probe| {
                        let x = rect.left + (rect.right - rect.left) * probe / 13;
                        let p = row * stride + x as usize * 4;
                        distance(p, p - offset * stride) >= 38
                            && distance(p, p + offset * stride) >= 38
                    }).count();
                    (score >= 8).then_some((score, y))
                }).max();
                rect.top = edge.map_or_else(|| (top + top_row * canvas_height).round() as u32,
                    |(_, y)| y as u32);
            }
            geometry.rectangles = Some(rectangles);
        }
        Ok(Some(geometry))
    }

    fn scale_about_center(ratio: f64, scale: f64) -> f64 {
        0.5 + (ratio - 0.5) * scale
    }

    fn title_bounds(width: u32, height: u32, slots: usize, scale: f64) -> Vec<BitmapBounds> {
        let (width, height) = (f64::from(width), f64::from(height));
        let canvas_width = width.min(height * 16.0 / 9.0);
        let canvas_height = height.min(width * 9.0 / 16.0);
        let left = (width - canvas_width) / 2.0;
        let top = (height - canvas_height) / 2.0;
        CARD_LEFTS[slots - 1].iter().map(|&x| BitmapBounds {
            X: (left + scale_about_center(x, scale) * canvas_width).round() as u32,
            Y: (top + scale_about_center(TITLE_TOP, scale) * canvas_height).round() as u32,
            Width: (CARD_WIDTH * canvas_width * scale).round() as u32,
            Height: (TITLE_HEIGHT * canvas_height * scale).round() as u32,
        }).collect()
    }

    fn live_title_bounds(
        width: u32, height: u32, scaled_width: u32, scaled_height: u32,
        slots: usize, geometry: Option<CardGeometry>,
    ) -> Vec<BitmapBounds> {
        let scale = geometry.map_or(1.0, |cards| cards.scale);
        let mut bounds = title_bounds(scaled_width, scaled_height, slots, scale);
        if let Some(rectangles) = geometry.and_then(|cards| cards.rectangles) {
            let sx = f64::from(scaled_width) / f64::from(width);
            let sy = f64::from(scaled_height) / f64::from(height);
            let canvas_height = f64::from(height).min(f64::from(width) * 9.0 / 16.0);
            for (region, rect) in bounds.iter_mut().zip(rectangles) {
                let x = (f64::from(rect.left) * sx).round() as u32;
                let right = (f64::from(rect.right) * sx).round() as u32;
                let tolerance = (f64::from(region.Width) * 0.10).round() as u32;
                if region.X.abs_diff(x) > tolerance || (region.X + region.Width).abs_diff(right) > tolerance {
                    region.X = x;
                    region.Width = right - x;
                }
                // The lower frame bounds the title, even when the artwork
                // obscures the top edge of the card.
                let title_top = f64::from(rect.bottom) - 0.068 * canvas_height * scale;
                let measured_y = (title_top.max(f64::from(rect.top)) * sy).round() as u32;
                // The default title band has already been calibrated for
                // line-wrapped labels. Follow measured displacement beyond
                // the thickness of the frame and the selection bar.
                if region.Y.abs_diff(measured_y) as f64 > canvas_height * 0.014 * sy {
                    region.Y = measured_y;
                }
            }
        }
        bounds
    }

    pub(super) fn reward_slot_alignment((width, height): (i32, i32), slots: usize, scale: f64) -> (Vec<i32>, i32) {
        let bounds = title_bounds(width as u32, height as u32, slots, scale);
        let canvas_height = f64::from(height).min(f64::from(width) * 9.0 / 16.0);
        let card_bottom = (f64::from(height) - canvas_height) / 2.0
            + scale_about_center(0.49, scale) * canvas_height;
        (
            bounds.iter().map(|slot| (slot.X + slot.Width / 2) as i32).collect(),
            card_bottom.round() as i32,
        )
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
        match mode {
            #[cfg(test)]
            Preprocess::Sauvola => super::sauvola::normalize(&mut pixels, bounds.Width as usize),
            #[cfg(test)]
            Preprocess::Local => super::contrast_lab::normalize(&mut pixels, bounds.Width as usize),
            _ => normalize_title(&mut pixels, mode),
        }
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
            let engines = if language.is_none() {
                automatic_engines(primary)
            } else {
                vec![primary.clone()]
            };
            read_layout(decoder, &engines, width, height, slots, None, None)
        })
    }

    pub(super) fn automatic_engines(primary: &OcrEngine) -> Vec<OcrEngine> {
        let preference = super::PREFERRED.load(std::sync::atomic::Ordering::Relaxed);
        prioritized_engines(primary, preference)
    }

    pub(super) fn prioritized_engines(primary: &OcrEngine, preference: u8) -> Vec<OcrEngine> {
        let primary_tag = primary
            .RecognizerLanguage()
            .and_then(|language| language.LanguageTag())
            .map(|tag| tag.to_string_lossy());
        let mut engines: Vec<_> = std::iter::once(primary.clone())
            .chain(automatic_fallbacks(primary_tag.as_deref().ok()).filter_map(|tag| engine(Some(tag)).ok()))
            .collect();
        let preferred = match preference {
            1 => "fr",
            2 => "en",
            _ => return engines,
        };
        // Keep every available fallback when the Windows language pack is absent.
        if let Some(position) = engines.iter().position(|engine| {
            engine.RecognizerLanguage().and_then(|language| language.LanguageTag())
                .is_ok_and(|tag| tag.to_string_lossy().split('-').next()
                    .is_some_and(|code| code.eq_ignore_ascii_case(preferred)))
        }) {
            engines[..=position].rotate_right(1);
        }
        engines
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

    fn title_scale(width: u32, height: u32, reference_width: f64) -> f64 {
        let canvas = f64::from(width).min(f64::from(height) * 16.0 / 9.0);
        (reference_width / canvas).clamp(1.0, 3.0)
    }

    pub(super) fn read_layout(
        decoder: &BitmapDecoder,
        engines: &[OcrEngine],
        width: u32,
        height: u32,
        slots: usize,
        geometry: Option<CardGeometry>,
        deadline: Option<std::time::Instant>,
    ) -> Result<Vec<Vec<String>>, String> {
        let limit = win(OcrEngine::MaxImageDimension(), "Lecture de la limite OCR")?;
        let mut readings = vec![vec![Vec::<String>::new(); slots]; engines.len()];
        // Crop after scaling, in the coordinates of the transformed image.
        // Different readings allow exact catalog validation downstream without guessing.
        use Preprocess::{Contrast, Gold, Raw};
        for (reference_width, mode, extend) in [
            (1920.0, Raw, false),
            (4608.0, Raw, false),
            (4608.0, Contrast, false),
            (4608.0, Gold, false),
            (1920.0, Raw, true),
            (4608.0, Raw, true),
            (4608.0, Contrast, true),
            (4608.0, Gold, true),
        ] {
            if extend && geometry.is_none() { continue; }
            // Small glyphs lose their descenders in the regular crop. Keep one
            // wider vertical pass, excluding the bright sides of the card.
            let small = extend && height < 720;
            if small && (reference_width != 4608.0 || !matches!(mode, Raw)) {
                continue;
            }
            #[cfg(test)]
            let mode = if small {
                match std::env::var("WFHELPER_OCR_TRIAL").as_deref() {
                    Ok("baseline") => continue,
                    Ok("sauvola") => Preprocess::Sauvola,
                    Ok("local") => Preprocess::Local,
                    Ok("otsu") => Contrast,
                    _ => mode,
                }
            } else { mode };
            let scale = if extend {
                title_scale(width, height, reference_width)
            } else {
                (reference_width / f64::from(width)).clamp(1.0, 3.0)
            };
            let scaled_width = (f64::from(width) * scale).round() as u32;
            let scaled_height = (f64::from(height) * scale).round() as u32;
            for (index, mut bounds) in live_title_bounds(width, height, scaled_width, scaled_height, slots, geometry).into_iter().enumerate() {
                // Include descenders without replacing the tighter crop that excludes bright frames.
                if extend {
                    let canvas = f64::from(scaled_height).min(f64::from(scaled_width) * 9.0 / 16.0);
                    bounds.Height += (0.0045 * canvas * geometry.unwrap().scale).round() as u32;
                    if small {
                        let inset = (canvas * 0.008).round() as u32;
                        if bounds.Width <= inset * 2 { continue; }
                        bounds.X += inset;
                        bounds.Width -= inset * 2;
                        bounds.Height += (canvas * 0.002).round() as u32;
                    }
                }
                if deadline.is_some_and(|deadline| std::time::Instant::now() >= deadline) {
                    return Err("Délai de reconnaissance dépassé.".into());
                }
                if bounds.Width > limit || bounds.Height > limit {
                    return Err("Zone de récompense trop grande pour l’OCR Windows.".into());
                }
                let bitmap = crop_title(decoder, bounds, scaled_width, scaled_height, mode)?;
                for (language, engine) in engines.iter().enumerate() {
                    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                        if language == 0 {
                            return Err("Délai de reconnaissance dépassé.".into());
                        }
                        break;
                    }
                    let text = if language == 0 {
                        read_title(engine, &bitmap)?
                    } else {
                        read_title(engine, &bitmap).unwrap_or(None)
                    };
                    let slot = &mut readings[language][index];
                    if let Some(text) = text.filter(|text| !slot.contains(text)) {
                        slot.push(text);
                    }
                }
            }
        }
        let mut candidates = vec![Vec::new(); slots];
        for language in readings {
            for (slot, titles) in candidates.iter_mut().zip(language) {
                for title in titles {
                    if !slot.contains(&title) {
                        slot.push(title);
                    }
                }
            }
        }
        Ok(candidates)
    }

    fn read_title_lines(result: &OcrResult, height: i32) -> Option<String> {
        let mut lines = Vec::new();
        for line in result.Lines().ok()? {
            let mut words = Vec::new();
            for word in line.Words().ok()? {
                let rect = word.BoundingRect().ok()?;
                if rect.Y + rect.Height / 2.0 < (height as f32) * 0.83 {
                    words.push((rect.X, rect.Y, word.Text().ok()?.to_string_lossy()));
                }
            }
            words.sort_by(|a, b| a.0.total_cmp(&b.0));
            if let Some(y) = words.iter().map(|word| word.1).min_by(f32::total_cmp) {
                lines.push((y, words.into_iter().map(|word| word.2).collect::<Vec<_>>().join(" ")));
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !(1..=2).contains(&lines.len()) { return None; }
        let title = lines.into_iter().map(|line| line.1).collect::<Vec<_>>().join(" ");
        (title.chars().count() <= MAX_TITLE_CHARS).then_some(title)
    }

    pub(super) fn retry_titles(
        decoder: &BitmapDecoder,
        engines: &[OcrEngine],
        width: u32,
        height: u32,
        readings: &mut [Vec<String>],
        missing: &[usize],
        geometry: Option<CardGeometry>,
        deadline: Instant,
    ) -> Result<(), String> {
        let limit = win(OcrEngine::MaxImageDimension(), "Lecture de la limite OCR")?;
        for (reference_width, mode) in [(3840.0, Preprocess::Raw), (5120.0, Preprocess::Contrast)] {
            let scale = (reference_width / f64::from(width)).clamp(1.0, 3.0);
            let scaled_width = (f64::from(width) * scale).round() as u32;
            let scaled_height = (f64::from(height) * scale).round() as u32;
            let canvas_height = f64::from(scaled_height).min(f64::from(scaled_width) * 9.0 / 16.0);
            let extra_bottom = (0.024 * canvas_height).round() as u32;
            let measured = live_title_bounds(width, height, scaled_width, scaled_height, readings.len(), geometry);
            let reference = title_bounds(scaled_width, scaled_height, readings.len(),
                geometry.map_or(1.0, |cards| cards.scale));
            for &column in missing {
                if Instant::now() >= deadline {
                    return Ok(());
                }
                let mut region = measured[column];
                if matches!(mode, Preprocess::Raw) {
                    let calibrated = reference[column];
                    if region.X.abs_diff(calibrated.X) < calibrated.Width / 6 {
                        region.X = calibrated.X;
                        region.Width = calibrated.Width;
                    }
                }
                region.Height += extra_bottom;
                if region.Width < 20 { continue; }
                if region.Width > limit || region.Height > limit {
                    continue;
                }
                let bitmap = crop_title(decoder, region, scaled_width, scaled_height, mode)?;
                let slot = &mut readings[column];
                for engine in engines {
                    if Instant::now() >= deadline {
                        return Ok(());
                    }
                    let Ok(result) = engine.RecognizeAsync(&bitmap).and_then(|op| op.get()) else { continue };
                    let plain = result.Text().ok().map(|text| text.to_string_lossy())
                        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
                        .filter(|text| !text.is_empty() && text.chars().count() <= MAX_TITLE_CHARS);
                    for title in [plain, read_title_lines(&result, region.Height as i32)]
                        .into_iter().flatten() {
                        if !slot.contains(&title) {
                            slot.push(title);
                        }
                    }
                }
            }
        }
        Ok(())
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
            let regular = title_bounds(1920, 1080, 4, 1.0);
            let ultrawide = title_bounds(2560, 1080, 4, 1.0);
            assert_eq!(ultrawide.len(), 4);
            for (base, wide) in regular.iter().zip(ultrawide) {
                assert_eq!(wide.X, base.X + 320);
                assert_eq!(wide.Y, base.Y);
                assert_eq!(wide.Width, base.Width);
                assert_eq!(wide.Height, base.Height);
            }
        }

        #[test]
        fn reward_alignment_uses_the_ocr_columns_and_leaves_the_card_labels_clear() {
            for slots in 1..=4 {
                let (centers, top) = reward_slot_alignment((2560, 1440), slots, 1.0);
                let regions = title_bounds(2560, 1440, slots, 1.0);
                assert_eq!(centers.len(), slots);
                for (center, region) in centers.iter().zip(regions) {
                    assert_eq!(*center, (region.X + region.Width / 2) as i32);
                    assert!(top > (region.Y + region.Height) as i32);
                }
            }
        }

        #[test]
        fn measured_cards_override_centers_for_an_offset_row() {
            let cards = CardGeometry {
                count: 3,
                scale: 0.9,
                rectangles: Some([
                    CardRect { left: 850, top: 320, right: 1130, bottom: 648 },
                    CardRect { left: 1145, top: 320, right: 1425, bottom: 648 },
                    CardRect { left: 1450, top: 320, right: 1730, bottom: 648 },
                    CardRect::default(),
                ]),
            };
            let (centers, top) = super::super::reward_slot_alignment((2560, 1440), 3, Some(cards));
            assert_eq!(centers, [990, 1285, 1590]);
            assert_eq!(top, 709);
            let titles = live_title_bounds(2560, 1440, 2560, 1440, 3, Some(cards));
            for (title, card) in titles.iter().zip(cards.rectangles.unwrap()) {
                assert!(title.X.abs_diff(card.left) <= title.Width / 10);
                assert!(title.Y + title.Height < top as u32);
            }
        }

        #[test]
        fn compact_geometry_keeps_overlay_under_every_original_column() {
            let (centers, top) = reward_slot_alignment((2560, 1440), 3, 0.75);
            assert_eq!(centers, [1036, 1280, 1524]);
            assert_eq!(top, 709);
            let titles = title_bounds(2560, 1440, 3, 0.75);
            for (center, title) in centers.iter().zip(titles) {
                assert_eq!(*center, (title.X + title.Width / 2) as i32);
                assert!(top > (title.Y + title.Height) as i32);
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
