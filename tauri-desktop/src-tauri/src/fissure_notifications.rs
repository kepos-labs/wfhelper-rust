use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tauri::Manager;
use tauri_plugin_notification::NotificationExt;
use wfhelper_rust::world::{self, Fissure};

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct Occurrence {
    id: String,
    end: i64,
}

#[derive(Default)]
struct Feed {
    source: Option<i64>,
    active: BTreeMap<Occurrence, String>,
    available: BTreeSet<Occurrence>,
    claimed: BTreeSet<Occurrence>,
}

impl Feed {
    fn observe(&mut self, source: i64, data: BTreeMap<Occurrence, String>, now: i64) {
        if self.source.is_some_and(|earlier| source <= earlier) {
            return;
        }
        self.claimed.retain(|entry| entry.end > now);
        self.available.retain(|entry| data.contains_key(entry));
        if self.source.is_some() {
            self.available.extend(
                data.keys()
                    .filter(|entry| {
                        !self.active.contains_key(*entry) && !self.claimed.contains(*entry)
                    })
                    .cloned(),
            );
        }
        self.source = Some(source);
        self.active = data;
    }

    fn take(&mut self, occurrence: Occurrence, now: i64) -> Option<String> {
        if occurrence.end <= now || !self.available.remove(&occurrence) {
            return None;
        }
        let body = self.active.get(&occurrence)?.clone();
        self.claimed.insert(occurrence);
        Some(body)
    }
}

static FEED: Mutex<Feed> = Mutex::new(Feed {
    source: None,
    active: BTreeMap::new(),
    available: BTreeSet::new(),
    claimed: BTreeSet::new(),
});

const REFRESH_INTERVAL: Duration = Duration::from_secs(5 * 60);

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExpirationSettings {
    minutes: i64,
    baro: bool,
    cycles: BTreeSet<String>,
    tiers: BTreeSet<String>,
}

impl ExpirationSettings {
    fn valid(&self) -> bool {
        [3, 5, 15, 30, 60].contains(&self.minutes)
            && self.cycles.iter().all(|name| {
                ["Terre", "Cetus", "Vallée Orbis", "Puy de Cambion", "Duviri"]
                    .contains(&name.as_str())
            })
            && self.tiers.iter().all(|tier| {
                ["Lith", "Meso", "Neo", "Axi", "Requiem", "Omnia"].contains(&tier.as_str())
            })
    }

    fn enabled(&self) -> bool {
        self.baro || !self.cycles.is_empty() || !self.tiers.is_empty()
    }

    fn matches(&self, rotation: &Rotation) -> bool {
        match &rotation.selection {
            Selection::Baro => self.baro,
            Selection::Cycle(name) => self.cycles.contains(*name),
            Selection::Fissure(tier) => self.tiers.contains(tier),
        }
    }
}

enum Selection {
    Baro,
    Cycle(&'static str),
    Fissure(String),
}

struct Rotation {
    selection: Selection,
    start: Option<i64>,
    title: &'static str,
    body: String,
}

struct Due {
    occurrence: Occurrence,
    title: &'static str,
    body: String,
}

#[derive(Default)]
struct Expirations {
    source: Option<i64>,
    active: BTreeMap<Occurrence, Rotation>,
    claimed: BTreeSet<Occurrence>,
    settings: ExpirationSettings,
    started: bool,
    observed_at: Option<Instant>,
}

impl Expirations {
    fn observe(&mut self, source: i64, data: BTreeMap<Occurrence, Rotation>, now: i64) {
        if self.source.is_some_and(|earlier| source <= earlier) {
            return;
        }
        self.source = Some(source);
        self.active = data;
        self.claimed.retain(|entry| entry.end > now);
    }

    fn wait_until_due(&self, now: i64) -> Duration {
        let lead = self.settings.minutes * 60_000;
        let next = self
            .active
            .iter()
            .filter(|(entry, rotation)| {
                entry.end > now && !self.claimed.contains(*entry) && self.settings.matches(rotation)
            })
            .map(|(entry, rotation)| {
                let lead_start = entry.end.saturating_sub(lead);
                lead_start
                    .max(rotation.start.unwrap_or(lead_start))
                    .saturating_sub(now)
            })
            .min()
            .unwrap_or(30_000);
        // Recheck the wall clock periodically for suspend, reconnect and clock jumps.
        Duration::from_millis(next.clamp(1, 30_000) as u64)
    }

    fn still_due(&self, occurrence: &Occurrence, now: i64) -> bool {
        let remaining = occurrence.end.saturating_sub(now);
        remaining > 0
            && remaining <= self.settings.minutes * 60_000
            && self.active.get(occurrence).is_some_and(|rotation| {
                rotation.start.is_none_or(|start| start <= now) && self.settings.matches(rotation)
            })
    }

    fn due(&mut self, now: i64) -> Vec<Due> {
        let lead = self.settings.minutes * 60_000;
        self.active
            .iter()
            .filter(|(entry, rotation)| {
                let remaining = entry.end.saturating_sub(now);
                remaining > 0
                    && remaining <= lead
                    && rotation.start.is_none_or(|start| start <= now)
                    && self.settings.matches(rotation)
                    && self.claimed.insert((*entry).clone())
            })
            .map(|(entry, rotation)| Due {
                occurrence: entry.clone(),
                title: rotation.title,
                body: rotation.body.clone(),
            })
            .collect()
    }
}

static EXPIRATIONS: std::sync::LazyLock<Mutex<Expirations>> =
    std::sync::LazyLock::new(|| Mutex::new(Expirations::default()));
static WAKE: Condvar = Condvar::new();

pub(super) fn observe_expirations(state: &world::WorldState, now: i64) {
    let Some(source) = state.source_timestamp_ms else {
        return;
    };
    let mut active = BTreeMap::new();
    if let Some(baro) = &state.baro {
        active.insert(
            Occurrence {
                id: "baro:departure".into(),
                end: baro.end_ms,
            },
            Rotation {
                selection: Selection::Baro,
                start: Some(baro.start_ms),
                title: "Départ de Baro Ki’Teer",
                body: baro.location.clone(),
            },
        );
    }
    for cycle in &state.cycles {
        let (_, name) = super::cycle_labels(cycle.kind);
        active.insert(
            Occurrence {
                id: format!("cycle:{name}"),
                end: cycle.end_ms,
            },
            Rotation {
                selection: Selection::Cycle(name),
                start: cycle.start_ms,
                title: "Fin de cycle",
                body: name.to_owned(),
            },
        );
    }
    for fissure in &state.fissures {
        if fissure.id.len() > 256 {
            continue;
        }
        active.insert(
            Occurrence {
                id: format!("fissure:{}", fissure.id),
                end: fissure.end_ms,
            },
            Rotation {
                selection: Selection::Fissure(fissure.tier.clone()),
                start: fissure.start_ms,
                title: "Fin de fissure",
                body: format!("{} · {} · {}", fissure.tier, fissure.mission, fissure.node),
            },
        );
    }
    if let Ok(mut state) = EXPIRATIONS.lock() {
        state.observe(source, active, now);
        state.observed_at = Some(Instant::now());
        WAKE.notify_one();
    }
}

fn now_ms() -> i64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64
}

fn refresh_expirations() {
    if let Ok(payload) = crate::fetch_json(world::PC_ENDPOINT) {
        let now = now_ms();
        if let Ok(state) = world::parse(&payload, now) {
            observe_expirations(&state, now);
        }
    }
}

fn claim_delivery(
    directory: &std::path::Path,
    occurrence: &Occurrence,
    now: i64,
) -> Result<bool, String> {
    use std::{
        fs,
        io::{self, Read, Write},
    };

    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("world-expirations.lock"))
        .map_err(|error| error.to_string())?;
    lock.lock().map_err(|error| error.to_string())?;

    let path = directory.join("world-expirations.json");
    let mut claims: BTreeSet<Occurrence> = match fs::File::open(&path) {
        Ok(file) => {
            const MAX_BYTES: u64 = 512 * 1024;
            let mut bytes = Vec::new();
            file.take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
            if bytes.len() as u64 > MAX_BYTES {
                return Err("Historique des rappels trop volumineux.".into());
            }
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeSet::new(),
        Err(error) => return Err(error.to_string()),
    };
    claims.retain(|entry| entry.end > now);
    if occurrence.end <= now || !claims.insert(occurrence.clone()) {
        return Ok(false);
    }
    let temp = directory.join(format!(".world-expirations-{}.tmp", std::process::id()));
    let mut file = fs::File::create(&temp).map_err(|error| error.to_string())?;
    let result = serde_json::to_writer(&mut file, &claims)
        .map_err(|error| error.to_string())
        .and_then(|_| {
            file.flush()
                .and_then(|_| file.sync_all())
                .map_err(|error| error.to_string())
        });
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path).map_err(|error| error.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result.map(|_| true)
}

fn run_expirations(app: tauri::AppHandle, directory: std::path::PathBuf) {
    let mut last_attempt = None::<Instant>;
    let Ok(mut state) = EXPIRATIONS.lock() else {
        return;
    };
    loop {
        if !state.settings.enabled() {
            last_attempt = None;
            let Ok(next) = WAKE.wait(state) else { return };
            state = next;
            continue;
        }
        let refresh_due = state
            .observed_at
            .is_none_or(|time| time.elapsed() >= REFRESH_INTERVAL)
            && last_attempt.is_none_or(|time| time.elapsed() >= REFRESH_INTERVAL);
        if refresh_due {
            last_attempt = Some(Instant::now());
            tauri::async_runtime::spawn_blocking(refresh_expirations);
        }
        let now = now_ms();
        let due = state.due(now);
        drop(state);
        for alert in due {
            let delivery_time = now_ms();
            let Ok(latest) = EXPIRATIONS.lock() else {
                return;
            };
            if !latest.still_due(&alert.occurrence, delivery_time)
                || !claim_delivery(&directory, &alert.occurrence, delivery_time).unwrap_or(false)
            {
                continue;
            }
            drop(latest);
            let left = (alert.occurrence.end - delivery_time + 59_999) / 60_000;
            let _ = app
                .notification()
                .builder()
                .title(alert.title)
                .body(format!("{} · dans {left} min", alert.body))
                .show();
        }
        let Ok(next) = EXPIRATIONS.lock() else { return };
        // A fresh snapshot or preferences can arrive while a reminder is sent.
        // Recompute the wait under the lock before sleeping.
        let wait = next.wait_until_due(now_ms());
        let Ok((next, _)) = WAKE.wait_timeout(next, wait) else {
            return;
        };
        state = next;
    }
}

#[tauri::command]
pub(crate) fn configure_world_expirations(
    app: tauri::AppHandle,
    settings: ExpirationSettings,
) -> Result<(), String> {
    if !settings.valid() {
        return Err("Préférences de rotation invalides.".into());
    }
    let mut state = EXPIRATIONS.lock().map_err(|error| error.to_string())?;
    if settings.enabled() && !state.started {
        let directory = app
            .path()
            .app_config_dir()
            .map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        std::thread::Builder::new()
            .name("world-expirations".into())
            .spawn(move || run_expirations(app, directory))
            .map_err(|error| error.to_string())?;
        state.started = true;
    }
    state.settings = settings;
    WAKE.notify_one();
    Ok(())
}

pub(super) fn observe(source: Option<i64>, fissures: &[Fissure], now: i64) {
    let Some(source) = source else { return };
    if let Ok(mut feed) = FEED.lock() {
        let data = fissures
            .iter()
            .filter(|row| row.end_ms > now && row.id.len() <= 256)
            .map(|row| {
                (
                    Occurrence {
                        id: row.id.clone(),
                        end: row.end_ms,
                    },
                    format!("{} · {} · {}", row.tier, row.mission, row.node),
                )
            })
            .collect();
        feed.observe(source, data, now);
    }
}

#[tauri::command]
pub(crate) async fn notify_new_fissure(
    app: tauri::AppHandle,
    id: String,
    end: i64,
) -> Result<bool, String> {
    if id.is_empty() || id.len() > 256 {
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
        let body = FEED
            .lock()
            .map_err(|error| error.to_string())?
            .take(Occurrence { id, end }, now);
        let Some(body) = body else { return Ok(false) };
        app.notification()
            .builder()
            .title("Nouvelle fissure")
            .body(body)
            .show()
            .map(|_| true)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_expirations_respect_lead_selection_and_newer_public_windows() {
        let first = Occurrence {
            id: "cycle:Cetus".into(),
            end: 240_000,
        };
        let row = || Rotation {
            selection: Selection::Cycle("Cetus"),
            start: None,
            title: "Cycle",
            body: "Cetus".into(),
        };
        let rival = Occurrence {
            id: "fissure:other-tier".into(),
            end: first.end,
        };
        let mut state = Expirations {
            settings: ExpirationSettings {
                minutes: 3,
                cycles: BTreeSet::from(["Cetus".into()]),
                ..ExpirationSettings::default()
            },
            ..Expirations::default()
        };
        state.observe(
            1,
            BTreeMap::from([
                (first.clone(), row()),
                (
                    rival,
                    Rotation {
                        selection: Selection::Fissure("Axi".into()),
                        ..row()
                    },
                ),
            ]),
            10,
        );
        assert_eq!(state.wait_until_due(59_000), Duration::from_secs(1));
        assert!(state.due(59_999).is_empty());
        assert_eq!(
            state
                .due(60_000)
                .into_iter()
                .map(|due| due.occurrence)
                .collect::<Vec<_>>(),
            [first.clone()]
        );
        assert!(state.due(60_001).is_empty());
        assert_eq!(state.wait_until_due(60_001), Duration::from_secs(30));
        let next = Occurrence {
            end: 250_000,
            ..first
        };
        state.observe(2, BTreeMap::new(), 60_001);
        state.observe(1, BTreeMap::from([(next.clone(), row())]), 60_001);
        assert!(state.due(70_000).is_empty());
        assert!(!state.still_due(&next, 70_000));
        state.observe(3, BTreeMap::from([(next.clone(), row())]), 60_001);
        assert!(state.due(250_000).is_empty());
        assert!(state.still_due(&next, 70_000));
        state.settings.cycles.clear();
        assert!(!state.still_due(&next, 70_000));
        assert!(state.due(70_000).is_empty());
    }

    #[test]
    fn world_expiration_ledger_deduplicates_independent_claimants_and_renewed_windows() {
        let path = std::env::temp_dir().join(format!(
            "wfhelper-expiration-{}-{}",
            std::process::id(),
            UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let first = Occurrence {
            id: "baro:departure".into(),
            end: 1000,
        };
        let (one, two) = std::thread::scope(|scope| {
            let one = scope.spawn(|| claim_delivery(&path, &first, 900).unwrap());
            let two = scope.spawn(|| claim_delivery(&path, &first, 900).unwrap());
            (one.join().unwrap(), two.join().unwrap())
        });
        assert_ne!(one, two);
        assert!(!claim_delivery(&path, &first, 999).unwrap());
        let renewed = Occurrence { end: 1100, ..first };
        assert!(claim_delivery(&path, &renewed, 1050).unwrap());
        assert!(!claim_delivery(&path, &renewed, 1100).unwrap());
        for name in ["world-expirations.json", "world-expirations.lock"] {
            std::fs::remove_file(path.join(name)).unwrap();
        }
        std::fs::remove_dir(path).unwrap();
    }

    #[test]
    fn native_claim_uses_exact_fresh_occurrence_and_delivers_only_once() {
        let first = Occurrence {
            id: "first".into(),
            end: 100,
        };
        let second = Occurrence {
            id: "second".into(),
            end: 110,
        };
        let mut feed = Feed::default();
        feed.observe(10, BTreeMap::from([(first.clone(), "old".into())]), 10);
        assert!(feed.take(first.clone(), 10).is_none());
        feed.observe(
            20,
            BTreeMap::from([
                (first.clone(), "old".into()),
                (second.clone(), "new".into()),
            ]),
            20,
        );
        assert!(feed
            .take(
                Occurrence {
                    end: 109,
                    ..second.clone()
                },
                20
            )
            .is_none());
        assert!(feed.take(first.clone(), 20).is_none());
        assert_eq!(feed.take(second.clone(), 20), Some("new".into()));
        feed.observe(21, BTreeMap::new(), 21);
        feed.observe(19, BTreeMap::from([(second.clone(), "stale".into())]), 21);
        feed.observe(22, BTreeMap::from([(second.clone(), "same".into())]), 22);
        assert!(feed.take(second.clone(), 22).is_none());
        let renewed = Occurrence {
            end: 115,
            ..second.clone()
        };
        feed.observe(
            23,
            BTreeMap::from([(renewed.clone(), "renewed".into())]),
            23,
        );
        assert!(feed.take(renewed, 115).is_none());
    }
}
