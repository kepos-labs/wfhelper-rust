use std::fs::File;
use std::io::Read;
use tauri_plugin_dialog::DialogExt;

const MAX_BYTES: u64 = 32 * 1024 * 1024;

pub(super) fn choose_log(
    window: &tauri::WebviewWindow,
    title: &str,
) -> Result<Option<Vec<u8>>, String> {
    let Some(picked) = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(title)
        .add_filter("Journaux", &["log", "txt"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|_| "Journal local indisponible.")?;
    let file = File::open(path).map_err(|_| "Lecture du journal impossible.")?;
    let metadata = file
        .metadata()
        .map_err(|_| "Lecture du journal impossible.")?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err("Choisis un journal de 32 Mio au maximum.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Lecture du journal impossible.")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Choisis un journal de 32 Mio au maximum.".into());
    }
    Ok(Some(bytes))
}
