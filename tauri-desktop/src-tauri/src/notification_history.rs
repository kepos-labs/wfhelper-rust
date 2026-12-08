use crate::history_view::inventory::write_json_atomically;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};
use std::path::Path;
use std::sync::Mutex;
use tauri::{Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

const LIMIT: usize = 200;
const READ_LIMIT: u64 = 1024 * 1024;
static ACCESS: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Entry {
    id: String,
    at: String,
    kind: String,
    title: String,
    body: String,
}

impl Entry {
    fn bounded(mut self) -> Option<Self> {
        if self.id.is_empty()
            || self.id.len() > 96
            || chrono::DateTime::parse_from_rfc3339(&self.at).is_err()
            || !matches!(self.kind.as_str(), "world" | "trade" | "message" | "app")
        {
            return None;
        }
        self.title = self.title.chars().take(200).collect();
        self.body = self.body.chars().take(500).collect();
        Some(self)
    }
}

fn read_log(path: &Path) -> Result<Vec<Entry>, String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut buffer = Vec::new();
    file.take(READ_LIMIT + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| error.to_string())?;
    if buffer.len() as u64 > READ_LIMIT {
        return Err("Historique des notifications trop volumineux.".into());
    }
    let raw: Vec<serde_json::Value> =
        serde_json::from_slice(&buffer).map_err(|_| "Historique des notifications illisible.")?;
    Ok(raw
        .into_iter()
        .rev()
        .filter_map(|row| serde_json::from_value::<Entry>(row).ok()?.bounded())
        .take(LIMIT)
        .collect())
}

fn write_log(path: &Path, rows: &mut Vec<Entry>) -> Result<(), String> {
    rows.truncate(LIMIT);
    write_json_atomically(path, &rows.iter().rev().collect::<Vec<_>>())
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Action {
    List,
    Remove { id: String },
    Clear,
}

#[tauri::command]
pub(crate) async fn notification_history(
    app: tauri::AppHandle,
    action: Action,
) -> Result<Vec<Entry>, String> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|error| error.to_string())?
        .join("notification-log.json");
    tauri::async_runtime::spawn_blocking(move || {
        let _access = ACCESS.lock().map_err(|error| error.to_string())?;
        if matches!(action, Action::Clear) {
            let mut rows = Vec::new();
            write_log(&path, &mut rows)?;
            return Ok(rows);
        }
        let mut rows = read_log(&path)?;
        if let Action::Remove { id } = action {
            let before = rows.len();
            rows.retain(|entry| entry.id != id);
            if before != rows.len() {
                write_log(&path, &mut rows)?;
            }
        }
        Ok(rows)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn deliver_world(app: &tauri::AppHandle, title: &str, body: &str) {
    // Preserve native delivery if the user profile is unavailable.
    let _ = app.notification().builder().title(title).body(body).show();
    let now = Utc::now();
    let entry = Entry {
        id: format!(
            "{}-{}-{:x}",
            now.timestamp(),
            now.timestamp_subsec_nanos(),
            std::process::id()
        ),
        at: now.to_rfc3339_opts(SecondsFormat::Millis, true),
        kind: "world".into(),
        title: title.into(),
        body: body.into(),
    };
    let Some(entry) = entry.bounded() else { return };
    let Ok(path) = app.path().app_config_dir() else {
        return;
    };
    let path = path.join("notification-log.json");
    if (|| {
        let _access = ACCESS.lock().map_err(|error| error.to_string())?;
        let mut rows = read_log(&path)?;
        rows.insert(0, entry);
        write_log(&path, &mut rows)
    })()
    .is_ok()
    {
        let _ = app.emit_to("main", "notification-history-changed", ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_recent_entries_in_display_order_and_ignores_invalid_rows() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notification-log.json");
        assert!(read_log(&path).unwrap().is_empty());
        let mut rows = (0..205)
            .rev()
            .map(|number| Entry {
                id: number.to_string(),
                at: "2026-12-01T04:41:00Z".into(),
                kind: "world".into(),
                title: "Arbitrage à venir".into(),
                body: "Hepit · début dans 5 min".into(),
            })
            .collect::<Vec<_>>();
        rows[1].kind = "obsolete".into();
        rows[2].body = "é".repeat(900);
        write_log(&path, &mut rows).unwrap();
        let current = read_log(&path).unwrap();
        assert_eq!(current.len(), 199);
        assert_eq!(current.first().unwrap().id, "204");
        assert_eq!(current[1].id, "202");
        assert_eq!(current[1].body.chars().count(), 500);
        assert_eq!(current.last().unwrap().id, "5");
    }
}
