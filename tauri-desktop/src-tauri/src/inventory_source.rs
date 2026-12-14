use crate::{default_inventory_path, refresh_inventory, source_time, Inventory, Library};
use serde::Serialize;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::UNIX_EPOCH,
};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

const SETTINGS_LIMIT: u64 = 64 * 1024;

#[derive(Serialize)]
pub(crate) struct Source {
    path: Option<String>,
    accepted_path: Option<String>,
    automatic: bool,
    aleca: bool,
    configured: bool,
    disabled: bool,
    last_import: Option<u64>,
    revision: Option<String>,
    state: SourceState,
    warning: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum SourceState {
    Ready,
    Previous,
    Unavailable,
}

fn settings_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|directory| directory.join("inventory-source.json"))
        .map_err(|error| error.to_string())
}

#[derive(Debug, PartialEq, serde::Deserialize, Serialize)]
#[serde(untagged)]
enum Preference {
    Disabled { disabled: bool },
    Path(Option<PathBuf>),
}

fn read_preference(file: &Path) -> Option<Preference> {
    let mut bytes = Vec::new();
    fs::File::open(file)
        .ok()?
        .take(SETTINGS_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > SETTINGS_LIMIT {
        return None;
    }
    match serde_json::from_slice(&bytes).ok()? {
        Preference::Path(Some(path)) if !path.is_absolute() => None,
        Preference::Disabled { disabled: false } => None,
        preference => Some(preference),
    }
}

pub(crate) fn initialize(app: &tauri::AppHandle, library: &mut Library, argument: Option<PathBuf>) {
    let preference = argument
        .map(|path| Preference::Path(Some(path)))
        .or_else(|| settings_path(app).ok().and_then(|path| read_preference(&path)));
    library.inventory_configured = preference.is_some();
    match preference {
        Some(Preference::Path(path)) => library.inventory_override = path,
        Some(Preference::Disabled { disabled }) => library.inventory_disabled = disabled,
        None => library.inventory_disabled = true,
    }
}

fn save_preference(file: &Path, preference: &Preference) -> Result<(), String> {
    let directory = file.parent().ok_or("Dossier des réglages indisponible.")?;
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let nonce = UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
    let temporary = directory.join(format!(
        ".inventory-source-{}-{nonce}.tmp",
        std::process::id()
    ));
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| error.to_string())?;
    let written = serde_json::to_writer(&mut output, preference)
        .map_err(|error| error.to_string())
        .and_then(|_| {
            output
                .flush()
                .and_then(|_| output.sync_all())
                .map_err(|error| error.to_string())
        });
    drop(output);
    let result =
        written.and_then(|_| fs::rename(&temporary, file).map_err(|error| error.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

fn source(library: &Library, warning: Option<String>) -> Source {
    let last_import = source_time(&library.inventory);
    let state = match (library.inventory.modified(), &warning) {
        (Some(_), None) => SourceState::Ready,
        (Some(_), Some(_)) => SourceState::Previous,
        (None, _) => SourceState::Unavailable,
    };
    Source {
        accepted_path: library.inventory.source_path()
            .filter(|_| !library.inventory_disabled)
            .map(|path| path.to_string_lossy().into_owned()),
        path: (!library.inventory_disabled)
            .then(|| library.inventory_override.clone().or_else(default_inventory_path))
            .flatten()
            .map(|path| path.to_string_lossy().into_owned()),
        automatic: !library.inventory_disabled && library.inventory_override.is_none(),
        aleca: !library.inventory_disabled
            && library.inventory_override.as_deref().is_some_and(wfhelper_rust::is_aleca_cache),
        configured: library.inventory_configured,
        disabled: library.inventory_disabled,
        last_import,
        revision: library.inventory.revision(),
        state,
        warning,
    }
}

#[derive(Serialize)]
pub(crate) struct InventoryExport {
    file_name: String,
    source: Source,
    previous_snapshot: bool,
}

pub(crate) fn write_export(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                "Ce fichier existe déjà. Choisis un nouveau nom.".to_owned()
            } else {
                error.to_string()
            }
        })?;
    let result = output.write_all(bytes).and_then(|_| output.sync_all());
    drop(output);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reselecting_the_active_automatic_source_keeps_its_last_valid_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("inventory.json");
        fs::write(&path, br#"{"MiscItems":[]}"#).unwrap();
        let inventory = Inventory::load(&path, None).unwrap().unwrap();
        let (replacement, warning) = prepare_source(&inventory, &path, true, true).unwrap();
        assert!(replacement.is_none() && warning.is_none());

        fs::write(&path, br#"{"MiscItems":["#).unwrap();
        let (replacement, warning) = prepare_source(&inventory, &path, true, true).unwrap();
        assert!(replacement.is_none() && warning.is_some());
        assert!(inventory.revision().is_some());

        let other_path = directory.path().join("missing.json");
        let (replacement, warning) = prepare_source(&inventory, &other_path, true, true).unwrap();
        assert!(replacement.is_none() && warning.is_some());
        let (replacement, warning) = prepare_source(&inventory, &other_path, true, false).unwrap();
        assert!(replacement.unwrap().revision().is_none() && warning.is_some());
        assert!(prepare_source(&inventory, &other_path, false, false).is_err());
    }

    #[test]
    fn persisted_inventory_preference_distinguishes_skip_from_legacy_automatic() {
        let nonce = UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!(
            "wfhelper-source-preference-{}-{nonce}.json",
            std::process::id()
        ));
        let disabled = Preference::Disabled { disabled: true };
        assert!(read_preference(&path).is_none());
        save_preference(&path, &disabled).unwrap();
        assert_eq!(read_preference(&path), Some(disabled));
        let mut library = Library { inventory_disabled: true, ..Library::default() };
        assert_eq!(refresh_inventory(&mut library), Ok(false));
        let disabled_source = source(&library, None);
        assert!(disabled_source.path.is_none());
        assert!(!disabled_source.automatic);
        save_preference(&path, &Preference::Path(None)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "null");
        assert_eq!(read_preference(&path), Some(Preference::Path(None)));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn source_reports_a_preserved_snapshot_only_after_a_successful_import() {
        let error = || Some("Fichier d’inventaire illisible".to_owned());
        let mut library = Library::default();
        assert!(matches!(
            source(&library, error()).state,
            SourceState::Unavailable
        ));
        let nonce = UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!(
            "wfhelper-source-{}-{nonce}.json",
            std::process::id()
        ));
        fs::write(&path, br#"{"MiscItems":[]}"#).unwrap();
        library.inventory_override = Some(path.clone());
        assert!(refresh_inventory(&mut library).unwrap());
        assert!(matches!(source(&library, None).state, SourceState::Ready));
        fs::write(&path, br#"{"MiscItems":["#).unwrap();
        let warning = refresh_inventory(&mut library).err();
        let previous = source(&library, warning);
        assert!(matches!(previous.state, SourceState::Previous));
        assert_eq!(previous.accepted_path.as_deref(), path.to_str());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn export_creates_a_new_file_and_preserves_existing_data_on_collision() {
        let nonce = UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!(
            "wfhelper-inventory-export-{}-{nonce}.json",
            std::process::id()
        ));
        let original = br#"{"MiscItems":[{"ItemType":"Rubedo","ItemCount":12}]}"#;
        write_export(&path, original).unwrap();
        let refusal = write_export(&path, b"{}").unwrap_err();
        let preserved = fs::read(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert!(refusal.contains("existe déjà"));
        assert_eq!(preserved, original);
    }
}

#[tauri::command]
pub(crate) async fn export_inventory(
    window: tauri::WebviewWindow,
) -> Result<Option<InventoryExport>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = window.state::<Mutex<Library>>();
        let (bytes, source, previous_snapshot) = {
            let mut library = state.lock().map_err(|error| error.to_string())?;
            let refreshed = refresh_inventory(&mut library);
            if library.inventory.modified().is_none() {
                return Err(refreshed
                    .err()
                    .unwrap_or_else(|| "Aucun inventaire chargé.".into()));
            }
            let mut bytes = Vec::new();
            library.inventory.export_json(&mut bytes)?;
            let warning = refreshed.err();
            let previous = warning.is_some();
            (bytes, source(&library, warning), previous)
        };
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Exporter un instantané d’inventaire")
            .set_file_name("wfhelper-inventaire.json")
            .add_filter("Fichiers JSON", &["json"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|error| error.to_string())?;
        write_export(&path, &bytes)?;
        Ok(Some(InventoryExport {
            file_name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            source,
            previous_snapshot,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn inventory_source(app: tauri::AppHandle) -> Result<Source, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let warning = refresh_inventory(&mut library).err();
        Ok(source(&library, warning))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn pick_inventory_file(
    window: tauri::WebviewWindow,
) -> Result<Option<String>, String> {
    pick_inventory(window, false).await
}

#[tauri::command]
pub(crate) async fn pick_aleca_inventory_file(
    window: tauri::WebviewWindow,
) -> Result<Option<String>, String> {
    pick_inventory(window, true).await
}

async fn pick_inventory(window: tauri::WebviewWindow, aleca: bool) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = window.dialog().file().set_parent(&window);
        let dialog = if aleca {
            let mut dialog = dialog.set_title("Choisir le cache AlecaFrame lastData.dat")
                .add_filter("Cache AlecaFrame", &["dat"]);
            if let Some(directory) = std::env::var_os("LOCALAPPDATA")
                .map(|path| PathBuf::from(path).join("AlecaFrame"))
                .filter(|path| path.is_absolute() && path.is_dir())
            {
                dialog = dialog.set_directory(directory);
            }
            dialog
        } else {
            dialog.set_title("Choisir un instantané d’inventaire")
                .add_filter("Fichiers JSON", &["json"])
        };
        dialog
            .blocking_pick_file()
            .map(|file| {
                let path = file.into_path().map_err(|error| error.to_string())?;
                if aleca && !wfhelper_rust::is_aleca_cache(&path) {
                    return Err("Sélectionne le fichier lastData.dat d’AlecaFrame.".into());
                }
                path.into_os_string()
                    .into_string()
                    .map_err(|_| "Le chemin contient des caractères non pris en charge.".into())
            })
            .transpose()
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn change_inventory_source(
    app: tauri::AppHandle,
    path: Option<String>,
) -> Result<Source, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if path.as_ref().is_some_and(|path| path.len() > 4096) {
            return Err("Chemin de fichier trop long.".into());
        }
        let proposed = path.map(PathBuf::from);
        let candidate = proposed
            .clone()
            .or_else(default_inventory_path)
            .ok_or("La source automatique est indisponible.")?;
        if !candidate.is_absolute() {
            return Err("Saisis le chemin absolu du fichier d’inventaire.".into());
        }
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let same_source = !library.inventory_disabled && library.inventory_override == proposed;
        let (inventory, warning) = prepare_source(&library.inventory, &candidate, proposed.is_none(), same_source)?;
        save_preference(&settings_path(&app)?, &Preference::Path(proposed.clone()))?;
        library.inventory_override = proposed;
        library.inventory_disabled = false;
        library.inventory_configured = true;
        if let Some(inventory) = inventory {
            if let Some(recorder) = &mut library.inventory_stats {
                if !same_source {
                    recorder.reset_source();
                }
                recorder.accept(&inventory);
            }
            library.inventory = inventory;
        }
        Ok(source(&library, warning))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn prepare_source(
    current: &Inventory,
    candidate: &Path,
    automatic: bool,
    same_source: bool,
) -> Result<(Option<Inventory>, Option<String>), String> {
    let previous = same_source.then(|| current.stamp_for(candidate)).flatten();
    match Inventory::load(candidate, previous) {
        Ok(inventory) => Ok((inventory, None)),
        Err(error) if automatic && same_source && current.modified().is_some() => {
            Ok((None, Some(error)))
        }
        Err(error) if automatic => Ok((Some(Inventory::default()), Some(error))),
        Err(error) => Err(error),
    }
}

#[tauri::command]
pub(crate) async fn set_inventory_disabled(app: tauri::AppHandle, disabled: bool) -> Result<Source, String> {
    if !disabled {
        return change_inventory_source(app, None).await;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        save_preference(&settings_path(&app)?, &Preference::Disabled { disabled })?;
        library.inventory_override = None;
        library.inventory_disabled = true;
        library.inventory_configured = true;
        if let Some(recorder) = &mut library.inventory_stats {
            recorder.reset_source();
        }
        library.inventory = Inventory::default();
        Ok(source(&library, None))
    })
    .await
    .map_err(|error| error.to_string())?
}
