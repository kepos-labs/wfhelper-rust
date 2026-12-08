use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tauri::Manager;
use wfhelper_rust::world::{self, FissureMode};

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct Occurrence {
    id: String,
    end: i64,
}

const REFRESH_INTERVAL: Duration = Duration::from_secs(5 * 60);
const MIN_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AlertSettings {
    minutes: i64,
    #[serde(default, rename = "cycleMinutes")]
    cycle_minutes: Option<i64>,
    baro: bool,
    #[serde(default, rename = "baroArrival")]
    baro_arrival: bool,
    #[serde(default, rename = "varziaRotation")]
    varzia_rotation: bool,
    cycles: BTreeSet<String>,
    tiers: BTreeSet<String>,
    rules: Vec<FissureRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FissureRule {
    tier: String,
    mission: String,
    mode: Difficulty,
    planet: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Difficulty {
    Any,
    Normal,
    Steel,
}

impl FissureRule {
    fn valid(&self) -> bool {
        self.tier.len() <= 16
            && !self.tier.is_empty()
            && self.mission.len() <= 40
            && !self.mission.is_empty()
            && self.planet.len() <= 32
            && !self.planet.is_empty()
    }

    fn matches(&self, fissure: &FissureAppearance) -> bool {
        let mission = normalized(&fissure.mission);
        let mission = if mission == "extermination" {
            "exterminate"
        } else {
            &mission
        };
        let steel = matches!(
            fissure.mode,
            FissureMode::SteelPath | FissureMode::SteelPathStorm
        );
        (self.tier == "any" || normalized(&self.tier) == normalized(&fissure.tier))
            && (self.mission == "any" || normalized(&self.mission) == mission)
            && match self.mode {
                Difficulty::Any => true,
                Difficulty::Normal => !steel,
                Difficulty::Steel => steel,
            }
            && (self.planet == "any"
                || normalized(&fissure.node).contains(&format!("({})", normalized(&self.planet))))
    }
}

fn normalized(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

struct FissureAppearance {
    tier: String,
    mission: String,
    mode: FissureMode,
    node: String,
}

impl AlertSettings {
    fn valid(&self) -> bool {
        [3, 5, 15, 30, 60].contains(&self.minutes)
            && self
                .cycle_minutes
                .is_none_or(|minutes| (0..=120).contains(&minutes))
            && self.cycles.iter().all(|name| {
                ["Terre", "Cetus", "Vallée Orbis", "Puy de Cambion", "Duviri"]
                    .contains(&name.as_str())
            })
            && self.tiers.iter().all(|tier| {
                ["Lith", "Meso", "Neo", "Axi", "Requiem", "Omnia"].contains(&tier.as_str())
            })
            && self.rules.len() <= 30
            && self.rules.iter().all(FissureRule::valid)
    }

    fn enabled(&self) -> bool {
        self.baro
            || self.baro_arrival
            || self.varzia_rotation
            || !self.cycles.is_empty()
            || !self.tiers.is_empty()
            || !self.rules.is_empty()
    }

    fn lead_ms(&self, selection: &Selection) -> i64 {
        let minutes = match selection {
            Selection::Cycle(..) => self.cycle_minutes.unwrap_or(self.minutes),
            _ => self.minutes,
        };
        minutes * 60_000
    }

    fn matches(&self, rotation: &Rotation) -> bool {
        match &rotation.selection {
            Selection::Baro => self.baro,
            Selection::VendorWindow(kind) | Selection::VendorTransition(kind) => match kind {
                VendorKind::Baro => self.baro_arrival,
                VendorKind::Varzia => self.varzia_rotation,
            },
            Selection::Cycle(name, _) | Selection::CycleStart(name, _) => {
                self.cycles.contains(*name)
            }
            Selection::Fissure(tier) => self.tiers.contains(tier),
            Selection::Appearance(fissure) => self.rules.iter().any(|rule| rule.matches(fissure)),
        }
    }
}

enum Selection {
    Baro,
    VendorWindow(VendorKind),
    VendorTransition(VendorKind),
    Cycle(&'static str, Option<&'static str>),
    CycleStart(&'static str, &'static str),
    Fissure(String),
    Appearance(FissureAppearance),
}

impl Selection {
    fn immediate(&self) -> bool {
        matches!(
            self,
            Self::Appearance(_) | Self::CycleStart(..) | Self::VendorTransition(_)
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VendorKind {
    Baro,
    Varzia,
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
    immediate: bool,
}

#[derive(Default)]
struct WorldAlerts {
    source: Option<i64>,
    active: BTreeMap<Occurrence, Rotation>,
    claimed: BTreeSet<Occurrence>,
    appeared: BTreeSet<Occurrence>,
    settings: AlertSettings,
    started: bool,
    observed_at: Option<Instant>,
}

impl WorldAlerts {
    fn refresh_boundary(&self, now: i64) -> Option<i64> {
        self.active
            .iter()
            .filter_map(|(entry, rotation)| {
                if !self.settings.matches(rotation) {
                    return None;
                }
                let boundary = match rotation.selection {
                    Selection::VendorWindow(VendorKind::Baro) => rotation
                        .start
                        .filter(|start| self.source.is_some_and(|source| source < *start))?,
                    Selection::Cycle(_, Some(_)) | Selection::VendorWindow(VendorKind::Varzia) => {
                        entry.end
                    }
                    _ => return None,
                };
                (boundary.saturating_add(5 * 60_000) > now).then_some(boundary)
            })
            .min()
    }

    fn vendor_transitions(
        &self,
        data: &BTreeMap<Occurrence, Rotation>,
        source: i64,
        now: i64,
    ) -> Vec<(Occurrence, Rotation)> {
        data.iter().filter_map(|(entry, rotation)| {
            let Selection::VendorWindow(kind) = rotation.selection else { return None };
            let start = rotation.start?;
            if entry.end <= now || start > now || start > source { return None }
            let previous_source = self.source?;
            let previous = self.active.iter().find(|(_, previous)| {
                matches!(previous.selection, Selection::VendorWindow(previous_kind) if previous_kind == kind)
            });
            let (id, title) = match kind {
                VendorKind::Baro => ("baro:arrival", "Arrivée de Baro Ki’Teer"),
                VendorKind::Varzia => ("varzia:rotation", "Nouvelle rotation de la Résurgence Prime"),
            };
            let key = Occurrence { id: id.into(), end: entry.end };
            let pending = self.active.contains_key(&key);
            let changed = match kind {
                VendorKind::Baro => previous_source < start && previous.is_none_or(|(previous, before)| {
                    before.start == Some(start) || previous.end <= start
                }),
                VendorKind::Varzia => previous.is_some_and(|(previous, _)| {
                    entry.end > previous.end && start >= previous.end
                }),
            };
            (pending || changed).then(|| (key, Rotation {
                selection: Selection::VendorTransition(kind), start: None, title, body: rotation.body.clone(),
            }))
        }).collect()
    }

    fn observe(&mut self, source: i64, mut data: BTreeMap<Occurrence, Rotation>, now: i64) {
        if self.source.is_some_and(|earlier| source <= earlier) {
            return;
        }
        let cycle_starts: Vec<_> = data
            .iter()
            .filter_map(|(entry, rotation)| {
                let Selection::Cycle(name, Some(phase)) = rotation.selection else {
                    return None;
                };
                if entry.end <= now || rotation.start.is_some_and(|start| start > now) {
                    return None;
                }
                let changed = self.active.iter().any(|(old_entry, old)| {
                    matches!(old.selection, Selection::Cycle(old_name, Some(old_phase))
                        if name == old_name && phase != old_phase && old_entry.end < entry.end)
                });
                let key = Occurrence {
                    id: format!("cycle-start:{name}"),
                    end: entry.end,
                };
                let pending = self.active.get(&key).is_some_and(|previous| {
                    matches!(previous.selection, Selection::CycleStart(_, previous_phase)
                        if previous_phase == phase)
                });
                (changed || pending).then(|| {
                    (
                        key,
                        Rotation {
                            selection: Selection::CycleStart(name, phase),
                            start: None,
                            title: name,
                            body: format!("Nouvelle phase · {phase}"),
                        },
                    )
                })
            })
            .collect();
        data.extend(cycle_starts);
        let vendor_transitions = self.vendor_transitions(&data, source, now);
        data.extend(vendor_transitions);
        self.appeared.retain(|entry| data.contains_key(entry));
        if self.source.is_some() {
            self.appeared
                .extend(data.iter().filter_map(|(entry, rotation)| {
                    (rotation.selection.immediate()
                        && !self.active.contains_key(entry)
                        && !self.claimed.contains(entry)
                        && entry.end > now
                        && self.settings.matches(rotation))
                    .then(|| entry.clone())
                }));
        }
        self.source = Some(source);
        self.active = data;
        self.claimed.retain(|entry| entry.end > now);
    }

    fn wait_until_due(&self, now: i64) -> Duration {
        let next = self
            .active
            .iter()
            .filter(|(entry, rotation)| {
                entry.end > now
                    && !matches!(rotation.selection, Selection::VendorWindow(_))
                    && !self.claimed.contains(*entry)
                    && self.settings.matches(rotation)
                    && (!rotation.selection.immediate() || self.appeared.contains(*entry))
            })
            .map(|(entry, rotation)| {
                if rotation.selection.immediate() {
                    return 0;
                }
                let lead_start = entry
                    .end
                    .saturating_sub(self.settings.lead_ms(&rotation.selection));
                lead_start
                    .max(rotation.start.unwrap_or(lead_start))
                    .saturating_sub(now)
            })
            .min()
            .unwrap_or(30_000);
        // Recheck the wall clock periodically for suspend, reconnect and clock jumps.
        let boundary = self
            .refresh_boundary(now)
            .filter(|&end| end > now)
            .map_or(30_000, |end| end.saturating_sub(now));
        Duration::from_millis(next.min(boundary).clamp(1, 30_000) as u64)
    }

    fn still_due(&self, occurrence: &Occurrence, now: i64) -> bool {
        let remaining = occurrence.end.saturating_sub(now);
        remaining > 0
            && self.active.get(occurrence).is_some_and(|rotation| {
                !matches!(rotation.selection, Selection::VendorWindow(_))
                    && self.settings.matches(rotation)
                    && if rotation.selection.immediate() {
                        self.appeared.contains(occurrence)
                    } else {
                        remaining <= self.settings.lead_ms(&rotation.selection)
                            && rotation.start.is_none_or(|start| start <= now)
                    }
            })
    }

    fn due(&mut self, now: i64) -> Vec<Due> {
        let due: Vec<_> = self
            .active
            .iter()
            .filter(|(entry, _)| !self.claimed.contains(*entry) && self.still_due(entry, now))
            .map(|(entry, rotation)| Due {
                occurrence: entry.clone(),
                title: rotation.title,
                body: rotation.body.clone(),
                immediate: rotation.selection.immediate(),
            })
            .collect();
        self.claimed
            .extend(due.iter().map(|alert| alert.occurrence.clone()));
        due
    }
}

static WORLD_ALERTS: std::sync::LazyLock<Mutex<WorldAlerts>> =
    std::sync::LazyLock::new(|| Mutex::new(WorldAlerts::default()));
static WAKE: Condvar = Condvar::new();

fn insert_vendor(
    active: &mut BTreeMap<Occurrence, Rotation>,
    kind: VendorKind,
    start: i64,
    end: i64,
    location: &str,
) {
    let id = match kind {
        VendorKind::Baro => "vendor:baro",
        VendorKind::Varzia => "vendor:varzia",
    };
    if start <= 0 || start >= end {
        return;
    }
    active.insert(
        Occurrence { id: id.into(), end },
        Rotation {
            selection: Selection::VendorWindow(kind),
            start: Some(start),
            title: "",
            body: location.into(),
        },
    );
}

pub(super) fn observe_world_alerts(
    state: &world::WorldState,
    payload: &serde_json::Value,
    now: i64,
) {
    let Some(source) = state.source_timestamp_ms else {
        return;
    };
    if !(-120_000..=15 * 60_000).contains(&now.saturating_sub(source)) {
        return;
    }
    let mut active = BTreeMap::new();
    if let Some(baro) = &state.baro {
        insert_vendor(
            &mut active,
            VendorKind::Baro,
            baro.start_ms,
            baro.end_ms,
            &baro.location,
        );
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
    let varzia = &payload["vaultTrader"];
    if let Some((start, end)) =
        super::time(&varzia["activation"]).zip(super::time(&varzia["expiry"]))
    {
        insert_vendor(
            &mut active,
            VendorKind::Varzia,
            start,
            end,
            varzia["location"].as_str().unwrap_or("Varzia"),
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
                selection: Selection::Cycle(name, cycle_phase(cycle)),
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
        let mode = if matches!(
            fissure.mode,
            FissureMode::SteelPath | FissureMode::SteelPathStorm
        ) {
            " · Route de l’Acier"
        } else {
            ""
        };
        active.insert(
            Occurrence {
                id: format!("appearance:{}", fissure.id),
                end: fissure.end_ms,
            },
            Rotation {
                selection: Selection::Appearance(FissureAppearance {
                    tier: fissure.tier.clone(),
                    mission: fissure.mission.clone(),
                    mode: fissure.mode,
                    node: fissure.node.clone(),
                }),
                start: None,
                title: "Nouvelle fissure",
                body: format!(
                    "{} · {} · {}{mode}",
                    fissure.tier, fissure.mission, fissure.node
                ),
            },
        );
    }
    if let Ok(mut state) = WORLD_ALERTS.lock() {
        state.observe(source, active, now);
        state.observed_at = Some(Instant::now());
        WAKE.notify_one();
    }
}

fn cycle_phase(cycle: &world::Cycle) -> Option<&'static str> {
    use world::CycleKind::*;
    match (cycle.kind, cycle.state.to_ascii_lowercase().as_str()) {
        (Earth | Cetus, "day") => Some("Jour"),
        (Earth | Cetus, "night") => Some("Nuit"),
        (OrbVallis, "warm") => Some("Chaud"),
        (OrbVallis, "cold") => Some("Froid"),
        (Cambion, "fass") => Some("Fass"),
        (Cambion, "vome") => Some("Vome"),
        (Duviri, "joy") => Some("Joie"),
        (Duviri, "anger") => Some("Colère"),
        (Duviri, "envy") => Some("Envie"),
        (Duviri, "sorrow") => Some("Chagrin"),
        (Duviri, "fear") => Some("Peur"),
        _ => None,
    }
}

fn now_ms() -> i64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64
}

fn refresh_world_alerts() {
    if let Ok(payload) = crate::fetch_json(world::PC_ENDPOINT) {
        let now = now_ms();
        if let Ok(state) = world::parse(&payload, now) {
            observe_world_alerts(&state, &payload, now);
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

fn run_world_alerts(app: tauri::AppHandle, directory: std::path::PathBuf) {
    let mut last_attempt = None::<Instant>;
    let Ok(mut state) = WORLD_ALERTS.lock() else {
        return;
    };
    loop {
        if !state.settings.enabled() {
            last_attempt = None;
            let Ok(next) = WAKE.wait(state) else { return };
            state = next;
            continue;
        }
        let now = now_ms();
        let boundary_reached = state.refresh_boundary(now).is_some_and(|end| end <= now);
        let refresh_due = (state
            .observed_at
            .is_none_or(|time| time.elapsed() >= REFRESH_INTERVAL)
            && last_attempt.is_none_or(|time| time.elapsed() >= REFRESH_INTERVAL))
            || (boundary_reached
                && last_attempt.is_none_or(|time| time.elapsed() >= MIN_REFRESH_INTERVAL));
        if refresh_due {
            last_attempt = Some(Instant::now());
            tauri::async_runtime::spawn_blocking(refresh_world_alerts);
        }
        let due = state.due(now);
        drop(state);
        for alert in due {
            let delivery_time = now_ms();
            let Ok(latest) = WORLD_ALERTS.lock() else {
                return;
            };
            if !latest.still_due(&alert.occurrence, delivery_time)
                || !claim_delivery(&directory, &alert.occurrence, delivery_time).unwrap_or(false)
            {
                continue;
            }
            drop(latest);
            let body = if alert.immediate {
                alert.body
            } else {
                let left = (alert.occurrence.end - delivery_time + 59_999) / 60_000;
                format!("{} · dans {left} min", alert.body)
            };
            crate::notification_history::deliver_world(&app, &alert.title, &body);
        }
        let Ok(next) = WORLD_ALERTS.lock() else {
            return;
        };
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
pub(crate) fn configure_world_alerts(
    app: tauri::AppHandle,
    settings: AlertSettings,
) -> Result<(), String> {
    if !settings.valid() {
        return Err("Préférences de rotation invalides.".into());
    }
    let mut state = WORLD_ALERTS.lock().map_err(|error| error.to_string())?;
    if settings.enabled() && !state.started {
        let directory = app
            .path()
            .app_config_dir()
            .map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        std::thread::Builder::new()
            .name("world-alerts".into())
            .spawn(move || run_world_alerts(app, directory))
            .map_err(|error| error.to_string())?;
        state.started = true;
    }
    state.settings = settings;
    WAKE.notify_one();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_arrival_and_rotation_require_fresh_evidence_and_deduplicate() {
        let now = 1_000_000;
        let windows = |baro_start, baro_end, varzia_start, varzia_end| {
            let mut rows = BTreeMap::new();
            insert_vendor(&mut rows, VendorKind::Baro, baro_start, baro_end, "Larunda");
            insert_vendor(
                &mut rows,
                VendorKind::Varzia,
                varzia_start,
                varzia_end,
                "Bazar de Maroo",
            );
            rows
        };
        let mut state = WorldAlerts::default();
        state.settings.baro_arrival = true;
        state.settings.varzia_rotation = true;
        let mut booted_during_visit = WorldAlerts::default();
        booted_during_visit.settings.baro_arrival = true;
        booted_during_visit.settings.varzia_rotation = true;
        booted_during_visit.observe(now, windows(now, now + 600_000, now, now + 800_000), now);
        assert!(booted_during_visit.due(now).is_empty());
        state.observe(
            now - 1,
            windows(now, now + 600_000, now - 60_000, now),
            now - 1,
        );
        assert!(state.due(now - 1).is_empty());
        assert_eq!(state.refresh_boundary(now - 1), Some(now));
        state.observe(
            now - 2,
            windows(now, now + 600_000, now, now + 800_000),
            now,
        );
        assert!(state.due(now).is_empty());
        state.observe(now, windows(now, now + 600_000, now, now + 800_000), now);
        let due = state.due(now);
        assert_eq!(
            due.iter()
                .map(|alert| alert.occurrence.id.as_str())
                .collect::<Vec<_>>(),
            ["baro:arrival", "varzia:rotation"]
        );
        state.observe(
            now + 1,
            windows(now, now + 600_000, now, now + 800_000),
            now + 1,
        );
        assert!(state.due(now + 1).is_empty());
        assert!(!state.still_due(&due[0].occurrence, now + 600_000));
        let directory = std::env::temp_dir().join(format!(
            "wfhelper-vendor-notices-{}-{}",
            std::process::id(),
            UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let departure = Occurrence {
            id: "baro:departure".into(),
            end: due[0].occurrence.end,
        };
        for occurrence in [&due[0].occurrence, &due[1].occurrence, &departure] {
            assert!(claim_delivery(&directory, occurrence, now).unwrap());
            assert!(!claim_delivery(&directory, occurrence, now + 1).unwrap());
        }
        std::fs::remove_file(directory.join("world-expirations.json")).unwrap();
        std::fs::remove_file(directory.join("world-expirations.lock")).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn cycle_lead_accepts_legacy_preferences_and_leaves_other_reminders_independent() {
        let legacy = serde_json::json!({
            "minutes": 15, "baro": true, "cycles": ["Cetus"], "tiers": [], "rules": []
        });
        let mut settings: AlertSettings = serde_json::from_value(legacy.clone()).unwrap();
        let cycle = Selection::Cycle("Cetus", Some("Jour"));
        assert!(settings.valid());
        assert_eq!(settings.lead_ms(&cycle), 900_000);
        for minutes in [-1, 0, 17, 120, 121] {
            let mut payload = legacy.clone();
            payload["cycleMinutes"] = minutes.into();
            settings = serde_json::from_value(payload).unwrap();
            assert_eq!(settings.valid(), (0..=120).contains(&minutes));
            assert_eq!(settings.lead_ms(&Selection::Baro), 900_000);
            assert_eq!(settings.lead_ms(&Selection::Fissure("Axi".into())), 900_000);
        }

        settings.cycle_minutes = Some(120);
        let occurrence = Occurrence {
            id: "cycle:Cetus".into(),
            end: 3_600_000,
        };
        let mut state = WorldAlerts {
            settings,
            ..WorldAlerts::default()
        };
        state.observe(
            1,
            BTreeMap::from([(
                occurrence.clone(),
                Rotation {
                    selection: cycle,
                    start: Some(0),
                    title: "Cycle",
                    body: "Cetus".into(),
                },
            )]),
            1,
        );
        assert!(state.still_due(&occurrence, 1));
        assert_eq!(state.wait_until_due(1), Duration::from_millis(1));
        state.settings.cycle_minutes = Some(0);
        assert!(!state.still_due(&occurrence, 3_599_999));
        assert!(!state.still_due(&occurrence, 3_600_000));
    }

    #[test]
    fn cycle_start_and_expiration_are_independent_and_stale_phases_do_not_notify() {
        let mut state = WorldAlerts::default();
        state.settings.minutes = 3;
        state.settings.cycles.insert("Cetus".into());
        let cycle = |phase, start, end| {
            BTreeMap::from([(
                Occurrence {
                    id: "cycle:Cetus".into(),
                    end,
                },
                Rotation {
                    selection: Selection::Cycle("Cetus", phase),
                    start: Some(start),
                    title: "Fin de cycle",
                    body: "Cetus".into(),
                },
            )])
        };
        state.observe(10, cycle(Some("Jour"), 0, 300_000), 10);
        assert!(state.due(10).is_empty());
        assert_eq!(state.refresh_boundary(298_000), Some(300_000));
        assert_eq!(state.refresh_boundary(300_001), Some(300_000));
        assert_eq!(state.refresh_boundary(600_000), None);
        let ending = state.due(120_000);
        assert_eq!(ending.len(), 1);
        assert!(!ending[0].immediate);
        assert_eq!(state.wait_until_due(298_000), Duration::from_secs(2));
        state.settings.cycle_minutes = Some(0);
        state.observe(300_000, cycle(Some("Nuit"), 300_000, 900_000), 300_000);
        state.observe(300_001, cycle(Some("Nuit"), 300_000, 900_000), 300_001);
        state.observe(20, cycle(Some("Jour"), 0, 300_000), 300_001);
        let start = state.due(300_001);
        assert_eq!(start.len(), 1);
        assert!(start[0].immediate);
        assert_eq!(start[0].body, "Nouvelle phase · Nuit");
        assert!(state.due(300_002).is_empty());
        assert!(state.due(720_000).is_empty());
        state.settings.cycle_minutes = Some(3);
        assert_eq!(state.due(720_000).len(), 1);
        state.observe(900_000, cycle(None, 900_000, 1_500_000), 900_000);
        state.observe(900_001, cycle(Some("Jour"), 900_000, 1_500_000), 900_001);
        assert!(state.due(900_001).is_empty());
    }

    #[test]
    fn world_expirations_respect_lead_selection_and_newer_public_windows() {
        let first = Occurrence {
            id: "cycle:Cetus".into(),
            end: 240_000,
        };
        let row = || Rotation {
            selection: Selection::Cycle("Cetus", Some("Jour")),
            start: None,
            title: "Cycle",
            body: "Cetus".into(),
        };
        let rival = Occurrence {
            id: "fissure:other-tier".into(),
            end: first.end,
        };
        let mut state = WorldAlerts {
            settings: AlertSettings {
                minutes: 3,
                cycles: BTreeSet::from(["Cetus".into()]),
                ..AlertSettings::default()
            },
            ..WorldAlerts::default()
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
        let appeared = Occurrence {
            id: "appearance:fissure-id".into(),
            end: 1000,
        };
        let expiring = Occurrence {
            id: "fissure:fissure-id".into(),
            end: 1000,
        };
        assert!(claim_delivery(&path, &appeared, 900).unwrap());
        assert!(!claim_delivery(&path, &appeared, 999).unwrap());
        assert!(claim_delivery(&path, &expiring, 999).unwrap());
        let renewed = Occurrence { end: 1100, ..first };
        assert!(claim_delivery(&path, &renewed, 1050).unwrap());
        assert!(!claim_delivery(&path, &renewed, 1100).unwrap());
        for name in ["world-expirations.json", "world-expirations.lock"] {
            std::fs::remove_file(path.join(name)).unwrap();
        }
        std::fs::remove_dir(path).unwrap();
    }

    #[test]
    fn native_appearance_observes_only_new_matching_occurrences() {
        let first = Occurrence {
            id: "appearance:baseline".into(),
            end: 100_000,
        };
        let match_id = Occurrence {
            id: "appearance:match".into(),
            end: 110_000,
        };
        let row = || Rotation {
            selection: Selection::Appearance(FissureAppearance {
                tier: "Axi".into(),
                mission: "Extermination".into(),
                mode: FissureMode::SteelPathStorm,
                node: "Node (Kuva Fortress)".into(),
            }),
            start: None,
            title: "Nouvelle fissure",
            body: "matching fissure".into(),
        };
        let mut state = WorldAlerts::default();
        state.settings.rules.push(FissureRule {
            tier: "Axi".into(),
            mission: "Exterminate".into(),
            mode: Difficulty::Steel,
            planet: "Kuva Fortress".into(),
        });
        assert!(state.settings.enabled());
        state.observe(10, BTreeMap::from([(first.clone(), row())]), 10);
        assert!(state.due(10).is_empty());
        state.observe(9, BTreeMap::from([(match_id.clone(), row())]), 11);
        assert!(state.due(11).is_empty());

        let mut wrong = row();
        if let Selection::Appearance(fissure) = &mut wrong.selection {
            fissure.mode = FissureMode::Normal;
        }
        let wrong_id = Occurrence {
            id: "appearance:normal".into(),
            end: 120_000,
        };
        state.observe(
            20,
            BTreeMap::from([(first, row()), (match_id.clone(), row()), (wrong_id, wrong)]),
            20,
        );
        assert_eq!(state.wait_until_due(20), Duration::from_millis(1));
        assert_eq!(
            state
                .due(20)
                .into_iter()
                .map(|due| due.occurrence)
                .collect::<Vec<_>>(),
            [match_id.clone()]
        );
        assert!(state.due(21).is_empty());
        let mut wrong_mission = row();
        let mut wrong_planet = row();
        let mut wrong_tier = row();
        if let Selection::Appearance(fissure) = &mut wrong_mission.selection {
            fissure.mission = "Capture".into();
        }
        if let Selection::Appearance(fissure) = &mut wrong_planet.selection {
            fissure.node = "Node (Earth)".into();
        }
        if let Selection::Appearance(fissure) = &mut wrong_tier.selection {
            fissure.tier = "Meso".into();
        }
        for rotation in [&wrong_mission, &wrong_planet, &wrong_tier] {
            assert!(!state.settings.matches(rotation));
        }
        state.settings.rules.clear();
        assert!(!state.still_due(&match_id, 21));
        state.observe(21, BTreeMap::new(), 21);
        assert!(state.appeared.is_empty());
    }
}
