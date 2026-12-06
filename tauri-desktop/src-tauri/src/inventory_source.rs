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
    automatic: bool,
    last_import: Option<u64>,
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

pub(crate) fn saved_override(app: &tauri::AppHandle) -> Option<PathBuf> {
    let mut bytes = Vec::new();
    fs::File::open(settings_path(app).ok()?)
        .ok()?
        .take(SETTINGS_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > SETTINGS_LIMIT {
        return None;
    }
    serde_json::from_slice::<Option<PathBuf>>(&bytes)
        .ok()?
        .filter(|path| path.is_absolute())
}

fn save_override(file: &Path, path: Option<&Path>) -> Result<(), String> {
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
    let written = serde_json::to_writer(&mut output, &path)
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
        path: library
            .inventory_override
            .clone()
            .or_else(default_inventory_path)
            .map(|path| path.to_string_lossy().into_owned()),
        automatic: library.inventory_override.is_none(),
        last_import,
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
        assert!(matches!(
            source(&library, warning).state,
            SourceState::Previous
        ));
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
    tauri::async_runtime::spawn_blocking(move || {
        window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choisir un instantané d’inventaire")
            .add_filter("Fichiers JSON", &["json"])
            .blocking_pick_file()
            .map(|file| {
                file.into_path()
                    .map_err(|error| error.to_string())?
                    .into_os_string()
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
            return Err("Saisis le chemin absolu du fichier JSON.".into());
        }
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let inventory =
            Inventory::load(&candidate, None)?.ok_or("Impossible de charger cet inventaire.")?;
        save_override(&settings_path(&app)?, proposed.as_deref())?;
        library.inventory_override = proposed;
        library.inventory = inventory;
        Ok(source(&library, None))
    })
    .await
    .map_err(|error| error.to_string())?
}
