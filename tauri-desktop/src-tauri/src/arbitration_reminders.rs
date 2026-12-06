#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persist_once_before_delivery_and_skip_closed_or_cancelled_slots() {
        let now = 60 * MINUTE;
        let mut settings = Settings::default();
        let slot = Reminder {
            key: "3600000:SolNode1".into(),
            start: now + MINUTE,
            node: "Hydron".into(),
            sent: false,
        };
        let late = Reminder {
            key: "late".into(),
            start: now,
            ..slot.clone()
        };
        let future = Reminder {
            key: "future".into(),
            start: now + 60 * MINUTE,
            ..slot.clone()
        };
        settings.rows = vec![slot.clone(), late, future];
        let notifications = settings.take_due(now);
        assert_eq!(notifications, [slot]);
        assert_eq!(settings.rows.len(), 2);
        let reloaded: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        let mut reloaded = reloaded;
        assert!(reloaded.take_due(now).is_empty());
        reloaded.rows.retain(|row| row.key != "future");
        assert!(reloaded.take_due(now + 59 * MINUTE).is_empty());
    }

    #[test]
    fn exact_listed_occurrence_is_required_for_scheduling() {
        let now = 60 * MINUTE;
        let mut reminders = ReminderState::default();
        let offered = Entry {
            epoch_ms: now + MINUTE,
            node_id: "SolNode1".into(),
            node: "Hydron".into(),
            mission: None,
            faction: None,
        };
        reminders.remember(&[offered], now);
        assert!(reminders
            .updated(Some("wrong"), Some(true), None, now)
            .is_err());
        let key = format!("{}:SolNode1", now + MINUTE);
        let settings = reminders
            .updated(Some(&key), Some(true), None, now)
            .unwrap();
        assert_eq!(settings.rows[0].node, "Hydron");
        reminders.settings = settings;
        assert!(reminders
            .updated(Some(&key), Some(false), None, now + 2 * MINUTE)
            .unwrap()
            .rows
            .is_empty());
        assert!(reminders.updated(None, None, Some(0), now).is_err());
        assert!(reminders.updated(None, None, Some(121), now).is_err());
    }

    #[test]
    fn another_worker_reloads_the_claimed_slot_instead_of_sending_twice() {
        let now = now_ms();
        let dir = std::env::temp_dir().join(format!(
            "wfhelper-reminders-{}-{}",
            std::process::id(),
            UNIX_EPOCH.elapsed().unwrap().as_nanos(),
        ));
        let path = dir.join("arbitration-reminders.json");
        let mut settings = Settings::default();
        settings.rows.push(Reminder {
            key: format!("{}:SolNode1", now + MINUTE),
            start: now + MINUTE,
            node: "Hydron".into(),
            sent: false,
        });
        save(&path, &settings).unwrap();
        let mut first = ReminderState {
            settings: settings.clone(),
            ..ReminderState::default()
        };
        let mut second = ReminderState {
            settings,
            ..ReminderState::default()
        };
        assert_eq!(update_delivery(&path, &mut first, now).unwrap().len(), 1);
        assert!(update_delivery(&path, &mut second, now).unwrap().is_empty());
        assert!(load(&path).unwrap().rows[0].sent);
        fs::remove_file(path).unwrap();
        fs::remove_file(dir.join("arbitration-reminders.lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
use crate::world_view::arbitrations::Entry;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::{Duration, UNIX_EPOCH},
};
use tauri::Manager;
use tauri_plugin_notification::NotificationExt;

const MINUTE: i64 = 60_000;
const LIMIT: usize = 200;
const BYTES: u64 = 128 * 1024;
const HORIZON: i64 = 60 * 24 * 60 * MINUTE;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Reminder {
    key: String,
    start: i64,
    node: String,
    sent: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Settings {
    lead_minutes: u8,
    rows: Vec<Reminder>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lead_minutes: 10,
            rows: Vec::new(),
        }
    }
}

impl Settings {
    fn take_due(&mut self, now: i64) -> Vec<Reminder> {
        self.rows.retain(|row| row.start > now);
        let lead = i64::from(self.lead_minutes) * MINUTE;
        self.rows
            .iter_mut()
            .filter_map(|row| {
                if row.sent || row.start - lead > now {
                    return None;
                }
                let notification = row.clone();
                row.sent = true;
                Some(notification)
            })
            .collect()
    }

    fn valid(&self, now: i64) -> bool {
        (1..=120).contains(&self.lead_minutes)
            && self.rows.len() <= LIMIT
            && self.rows.iter().all(|row| {
                let epoch = row.start.to_string();
                row.key.split_once(':').is_some_and(|(start, id)| {
                    start == epoch.as_str()
                        && (2..=120).contains(&id.len())
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_./:-".contains(&b))
                }) && valid_node(&row.node)
                    && (1..=now.saturating_add(HORIZON)).contains(&row.start)
            })
    }
}

#[derive(Default)]
struct ReminderState {
    settings: Settings,
    schedule: BTreeMap<String, Reminder>,
}

fn valid_node(node: &str) -> bool {
    !node.trim().is_empty() && node.chars().count() <= 150 && !node.chars().any(char::is_control)
}

impl ReminderState {
    fn remember(&mut self, rows: &[Entry], now: i64) {
        self.schedule = rows
            .iter()
            .filter(|row| row.epoch_ms > now && valid_node(&row.node))
            .map(|row| {
                let key = format!("{}:{}", row.epoch_ms, row.node_id);
                let slot = Reminder {
                    key: key.clone(),
                    start: row.epoch_ms,
                    node: row.node.clone(),
                    sent: false,
                };
                (key, slot)
            })
            .collect();
    }

    fn updated(
        &self,
        key: Option<&str>,
        enabled: Option<bool>,
        lead_minutes: Option<u8>,
        now: i64,
    ) -> Result<Settings, String> {
        let mut settings = self.settings.clone();
        settings.rows.retain(|row| row.start > now);
        if let Some(lead) = lead_minutes {
            if !(1..=120).contains(&lead) {
                return Err("Choisis un délai de 1 à 120 minutes.".into());
            }
            settings.lead_minutes = lead;
        }
        match (key, enabled) {
            (Some(key), Some(true)) if !settings.rows.iter().any(|row| row.key == key) => {
                let slot =
                    self.schedule.get(key).filter(|row| row.start > now).ok_or(
                        "Ce créneau d’arbitrage a expiré ou n’est plus dans le calendrier.",
                    )?;
                if settings.rows.len() == LIMIT {
                    return Err("La limite de 200 rappels est atteinte.".into());
                }
                settings.rows.push(slot.clone());
            }
            (Some(key), Some(false)) => settings.rows.retain(|row| row.key != key),
            (Some(_), Some(true)) | (None, None) => {}
            _ => return Err("Indique le créneau du rappel et son état.".into()),
        }
        Ok(settings)
    }
}

struct Reminders {
    path: Option<PathBuf>,
    state: Mutex<ReminderState>,
    wake: Condvar,
}

fn now_ms() -> i64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64
}

fn load(path: &Path) -> Result<Settings, String> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(error) => return Err(error.to_string()),
    };
    let mut buffer = Vec::new();
    file.take(BYTES + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| error.to_string())?;
    if buffer.len() as u64 > BYTES {
        return Err("Le fichier des rappels est trop volumineux.".into());
    }
    serde_json::from_slice::<Settings>(&buffer)
        .ok()
        .filter(|settings| settings.valid(now_ms()))
        .ok_or_else(|| "Le fichier des rappels est illisible. Il a été préservé.".into())
}

fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let dir = path.parent().ok_or("Dossier des rappels indisponible.")?;
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let nonce = UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
    let staged = dir.join(format!(".arbitrages-{}-{nonce}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)
        .map_err(|error| error.to_string())?;
    let written = serde_json::to_writer(&mut file, settings)
        .map_err(|error| error.to_string())
        .and_then(|_| {
            file.flush()
                .and_then(|_| file.sync_all())
                .map_err(|error| error.to_string())
        });
    drop(file);
    let result = written.and_then(|_| fs::rename(&staged, path).map_err(|error| error.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(staged);
    }
    result
}

fn lock_file(path: &Path) -> Result<fs::File, String> {
    let dir = path.parent().ok_or("Dossier des rappels indisponible.")?;
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("arbitration-reminders.lock"))
        .map_err(|error| error.to_string())?;
    file.lock().map_err(|error| error.to_string())?;
    Ok(file)
}

fn update_delivery(
    path: &Path,
    state: &mut ReminderState,
    now: i64,
) -> Result<Vec<Reminder>, String> {
    // Every process reloads inside the same file lock before claiming due slots.
    let _locked = lock_file(path)?;
    let previous = load(path)?;
    let mut next = previous.clone();
    let due = next.take_due(now);
    if next != previous {
        save(path, &next)?;
    }
    state.settings = next;
    Ok(due)
}

fn wait_and_deliver(app: tauri::AppHandle) {
    let runtime = app.state::<Reminders>();
    let Some(path) = runtime.path.as_deref() else {
        return;
    };
    let Ok(mut state) = runtime.state.lock() else {
        return;
    };
    loop {
        let due = update_delivery(path, &mut state, now_ms()).unwrap_or_default();
        let wait_seconds = if state.settings.rows.is_empty() {
            30
        } else {
            5
        };
        if !due.is_empty() {
            drop(state);
            for slot in due {
                let delta = slot.start - now_ms();
                if delta <= 0 {
                    continue;
                }
                let minutes = (delta + MINUTE - 1) / MINUTE;
                let _ = app
                    .notification()
                    .builder()
                    .title("Arbitrage à venir")
                    .body(format!("{} · début dans {minutes} min", slot.node))
                    .show();
            }
            let Ok(latest) = runtime.state.lock() else {
                return;
            };
            state = latest;
        }
        let Ok((next, _)) = runtime
            .wake
            .wait_timeout(state, Duration::from_secs(wait_seconds))
        else {
            return;
        };
        state = next;
    }
}

pub(crate) fn initialize(app: &tauri::AppHandle) -> io::Result<()> {
    let path = app
        .path()
        .app_config_dir()
        .ok()
        .map(|directory| directory.join("arbitration-reminders.json"));
    app.manage(Reminders {
        path,
        state: Mutex::new(ReminderState::default()),
        wake: Condvar::new(),
    });
    let app = app.clone();
    std::thread::Builder::new()
        .name("wfhelper-arbitration-reminders".into())
        .spawn(move || wait_and_deliver(app))?;
    Ok(())
}

pub(crate) fn register_schedule(app: &tauri::AppHandle, entries: &[Entry], now: i64) {
    if let Ok(mut state) = app.state::<Reminders>().state.lock() {
        state.remember(entries, now);
    }
}

#[tauri::command]
pub(crate) async fn arbitration_reminders(
    app: tauri::AppHandle,
    key: Option<String>,
    enabled: Option<bool>,
    lead_minutes: Option<u8>,
) -> Result<Settings, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<Reminders>();
        let path = runtime
            .path
            .as_deref()
            .ok_or("Dossier des rappels indisponible.")?;
        let mut state = runtime.state.lock().map_err(|error| error.to_string())?;
        let _locked = lock_file(path)?;
        state.settings = load(path)?;
        if key.is_some() || enabled.is_some() || lead_minutes.is_some() {
            let next = state.updated(key.as_deref(), enabled, lead_minutes, now_ms())?;
            if next != state.settings {
                save(path, &next)?;
                state.settings = next;
                runtime.wake.notify_one();
            }
        }
        Ok(state.settings.clone())
    })
    .await
    .map_err(|error| error.to_string())?
}
