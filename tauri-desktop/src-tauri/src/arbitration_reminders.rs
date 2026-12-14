#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_profiles_use_five_minutes_without_changing_existing_reminders() {
        let fresh: Settings = serde_json::from_str("{}").unwrap();
        let saved: Settings = serde_json::from_str(r#"{"leadMinutes":10}"#).unwrap();
        assert_eq!(fresh.lead_minutes, 5);
        assert_eq!(saved.lead_minutes, 10);
    }

    #[test]
    fn favorite_and_manual_notifications_share_a_durable_occurrence_claim() {
        let now = 120 * MINUTE;
        let start = now + MINUTE;
        let key = format!("{start}:SolNode1");
        let mut state = ReminderState::default();
        let offers = [
            Entry {
                epoch_ms: start,
                node_id: "SolNode1".into(),
                node: "Hydron".into(),
                mission: None,
                faction: None,
            },
            Entry {
                epoch_ms: start,
                node_id: "SolNode2".into(),
                node: "Hepit".into(),
                mission: None,
                faction: None,
            },
        ];
        state.remember(&offers, now);
        let mut settings = Settings::default();
        settings.favorite_nodes.insert("SolNode1".into());
        assert!(settings.take_due(now, &state.schedule).is_empty());
        settings.favorite_enabled = true;
        settings.rows.push(state.schedule[&key].clone());
        assert_eq!(settings.take_due(now, &state.schedule).len(), 1);
        assert!(settings.rows[0].sent);
        assert_eq!(settings.delivered[&key], start);
        let mut reopened: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        reopened.rows.clear();
        assert!(reopened.take_due(now, &state.schedule).is_empty());
        assert!(reopened.take_due(start, &state.schedule).is_empty());
        assert!(reopened.delivered.is_empty());
        assert!(
            serde_json::from_str::<Settings>(r#"{"leadMinutes":10,"rows":[]}"#)
                .unwrap()
                .favorite_nodes
                .is_empty()
        );
    }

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
        let notifications = settings.take_due(now, &BTreeMap::new());
        assert_eq!(notifications, [slot]);
        assert_eq!(settings.rows.len(), 2);
        let reloaded: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        let mut reloaded = reloaded;
        assert!(reloaded.take_due(now, &BTreeMap::new()).is_empty());
        reloaded.rows.retain(|row| row.key != "future");
        assert!(reloaded
            .take_due(now + 59 * MINUTE, &BTreeMap::new())
            .is_empty());
    }

    #[test]
    fn disabling_system_notifications_preserves_unexpired_bells_and_legacy_preferences() {
        let now = 120 * MINUTE;
        let mut settings: Settings = serde_json::from_str(r#"{"leadMinutes":5}"#).unwrap();
        assert!(settings.system_enabled);
        settings.system_enabled = false;
        settings.rows.push(Reminder {
            key: format!("{}:SolNode1", now + MINUTE),
            start: now + MINUTE,
            node: "Hydron".into(),
            sent: false,
        });
        assert!(settings.take_due(now, &BTreeMap::new()).is_empty());
        assert!(!settings.rows[0].sent);
        assert!(settings.delivered.is_empty());
        settings.system_enabled = true;
        assert_eq!(settings.take_due(now, &BTreeMap::new()).len(), 1);
        assert!(settings.take_due(now, &BTreeMap::new()).is_empty());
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
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::{Duration, Instant, UNIX_EPOCH},
};
use tauri::Manager;

const MINUTE: i64 = 60_000;
const LIMIT: usize = 200;
const BYTES: u64 = 128 * 1024;
const HORIZON: i64 = 60 * 24 * 60 * MINUTE;
const REFRESH_INTERVAL: Duration = Duration::from_secs(15 * 60);
const WORKER_RETRY: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Reminder {
    key: String,
    start: i64,
    node: String,
    sent: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Settings {
    lead_minutes: u8,
    system_enabled: bool,
    rows: Vec<Reminder>,
    favorite_enabled: bool,
    favorite_nodes: BTreeSet<String>,
    delivered: BTreeMap<String, i64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lead_minutes: 5,
            system_enabled: true,
            rows: Vec::new(),
            favorite_enabled: false,
            favorite_nodes: BTreeSet::new(),
            delivered: BTreeMap::new(),
        }
    }
}

impl Settings {
    fn take_due(&mut self, now: i64, schedule: &BTreeMap<String, Reminder>) -> Vec<Reminder> {
        self.rows.retain(|row| row.start > now);
        self.delivered.retain(|_, start| *start > now);
        if !self.system_enabled {
            return Vec::new();
        }
        let lead = i64::from(self.lead_minutes) * MINUTE;
        let mut due = Vec::new();
        for row in &mut self.rows {
            if self.delivered.contains_key(&row.key) {
                row.sent = true;
            } else if row.sent || row.start - lead <= now {
                if !row.sent {
                    due.push(row.clone());
                }
                row.sent = true;
                self.delivered.insert(row.key.clone(), row.start);
            }
        }
        if self.favorite_enabled && !self.favorite_nodes.is_empty() {
            for row in schedule.values() {
                let Some((_, id)) = row.key.split_once(':') else {
                    continue;
                };
                if row.start > now
                    && row.start - lead <= now
                    && self.favorite_nodes.contains(id)
                    && !self.delivered.contains_key(&row.key)
                {
                    due.push(row.clone());
                    self.delivered.insert(row.key.clone(), row.start);
                }
            }
        }
        due
    }

    fn valid(&self, now: i64) -> bool {
        (1..=120).contains(&self.lead_minutes)
            && self.rows.len() <= LIMIT
            && self.favorite_nodes.len() <= LIMIT
            && self.favorite_nodes.iter().all(|id| valid_node_id(id))
            && self.delivered.len() <= LIMIT * 2
            && self
                .delivered
                .iter()
                .all(|(key, start)| valid_occurrence(key, *start, now))
            && self
                .rows
                .iter()
                .all(|row| valid_occurrence(&row.key, row.start, now) && valid_node(&row.node))
    }
}

#[derive(Default)]
struct ReminderState {
    settings: Settings,
    schedule: BTreeMap<String, Reminder>,
    schedule_at: Option<Instant>,
    fetch_attempted: Option<Instant>,
}

fn valid_node_id(id: &str) -> bool {
    (2..=120).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./:-".contains(&b))
}

fn valid_occurrence(key: &str, start: i64, now: i64) -> bool {
    (1..=now.saturating_add(HORIZON)).contains(&start)
        && key
            .split_once(':')
            .is_some_and(|(epoch, id)| epoch.parse::<i64>() == Ok(start) && valid_node_id(id))
}

fn valid_node(node: &str) -> bool {
    !node.trim().is_empty() && node.chars().count() <= 150 && !node.chars().any(char::is_control)
}

impl ReminderState {
    fn remember(&mut self, rows: &[Entry], now: i64) {
        self.schedule_at = Some(Instant::now());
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
    let empty = BTreeMap::new();
    // At the refresh boundary wait for fresh data before claiming a favorite
    // occurrence, so a retired slot is not sent from a stale schedule.
    let schedule = if state
        .schedule_at
        .is_some_and(|at| at.elapsed() < REFRESH_INTERVAL)
    {
        &state.schedule
    } else {
        &empty
    };
    let due = next.take_due(now, schedule);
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
        let favorites = state.settings.system_enabled
            && state.settings.favorite_enabled
            && !state.settings.favorite_nodes.is_empty();
        let wait_seconds = if state.settings.rows.is_empty() && !favorites {
            30
        } else {
            5
        };
        let refresh_favorites = favorites
            && state
                .schedule_at
                .is_none_or(|at| at.elapsed() >= REFRESH_INTERVAL)
            && state
                .fetch_attempted
                .is_none_or(|at| at.elapsed() >= WORKER_RETRY);
        if refresh_favorites {
            state.fetch_attempted = Some(Instant::now());
            let backend = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Ok((rows, _)) = super::world_view::arbitrations::public_schedule() {
                    register_schedule(&backend, &rows, now_ms());
                }
            });
        }
        if !due.is_empty() {
            drop(state);
            for slot in due {
                let delta = slot.start - now_ms();
                if delta <= 0 {
                    continue;
                }
                let minutes = (delta + MINUTE - 1) / MINUTE;
                crate::notification_history::deliver_world(
                    &app,
                    "Arbitrage à venir",
                    &format!("{} · début dans {minutes} min", slot.node),
                );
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
    let runtime = app.state::<Reminders>();
    let Ok(mut state) = runtime.state.lock() else {
        return;
    };
    state.remember(entries, now);
    runtime.wake.notify_one();
}

#[tauri::command]
pub(crate) async fn arbitration_reminders(
    app: tauri::AppHandle,
    key: Option<String>,
    enabled: Option<bool>,
    lead_minutes: Option<u8>,
    favorite_enabled: Option<bool>,
    favorite_nodes: Option<Vec<String>>,
    favorite_node: Option<String>,
    system_enabled: Option<bool>,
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
        if key.is_some()
            || enabled.is_some()
            || lead_minutes.is_some()
            || favorite_enabled.is_some()
            || favorite_nodes.is_some()
            || favorite_node.is_some()
            || system_enabled.is_some()
        {
            let mut next = state.updated(key.as_deref(), enabled, lead_minutes, now_ms())?;
            if let Some(enabled) = system_enabled {
                next.system_enabled = enabled;
            }
            if let Some(enabled) = favorite_enabled {
                next.favorite_enabled = enabled;
            }
            if let Some(nodes) = favorite_nodes {
                if nodes.len() > LIMIT || !nodes.iter().all(|id| valid_node_id(id)) {
                    return Err("La liste des nœuds favoris est invalide.".into());
                }
                next.favorite_nodes = nodes.into_iter().collect();
            }
            if let Some(node) = favorite_node {
                if !valid_node_id(&node) {
                    return Err("L’identifiant du nœud favori est invalide.".into());
                }
                if !next.favorite_nodes.remove(&node) {
                    if next.favorite_nodes.len() == LIMIT {
                        return Err("La limite de 200 nœuds favoris est atteinte.".into());
                    }
                    next.favorite_nodes.insert(node);
                }
            }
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
