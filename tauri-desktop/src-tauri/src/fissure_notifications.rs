use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use tauri_plugin_notification::NotificationExt;
use wfhelper_rust::world::Fissure;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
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

#[derive(Default)]
struct Expirations {
    source: Option<i64>,
    active: BTreeMap<Occurrence, (&'static str, String)>,
    claimed: BTreeSet<Occurrence>,
}

impl Expirations {
    fn observe(
        &mut self,
        source: i64,
        data: BTreeMap<Occurrence, (&'static str, String)>,
        now: i64,
    ) {
        if self.source.is_some_and(|earlier| source <= earlier) {
            return;
        }
        self.source = Some(source);
        self.active = data;
        self.claimed.retain(|entry| entry.end > now);
    }

    fn take(
        &mut self,
        occurrence: Occurrence,
        now: i64,
        lead: i64,
    ) -> Option<(&'static str, String)> {
        let remaining = occurrence.end.checked_sub(now)?;
        if remaining <= 0 || remaining > lead || self.claimed.contains(&occurrence) {
            return None;
        }
        let item = self.active.get(&occurrence)?.clone();
        self.claimed.insert(occurrence);
        Some(item)
    }
}

static EXPIRATIONS: Mutex<Expirations> = Mutex::new(Expirations {
    source: None,
    active: BTreeMap::new(),
    claimed: BTreeSet::new(),
});

pub(super) fn observe_expirations(source: Option<i64>, snapshot: &Value, now: i64) {
    let Some(source) = source else { return };
    let mut active = BTreeMap::new();
    let mut add = |row: &Value,
                   kind: &str,
                   identity: Option<&str>,
                   title: &'static str,
                   body: Option<String>| {
        if let (Some(identity), Some(end), Some(body)) = (identity, row["end"].as_i64(), body) {
            if identity.len() <= 256 && end > now {
                active.insert(
                    Occurrence {
                        id: format!("{kind}:{identity}"),
                        end,
                    },
                    (title, body),
                );
            }
        }
    };
    let baro = &snapshot["baro"];
    if baro["start"].as_i64().is_some_and(|start| start <= now) {
        add(
            baro,
            "baro",
            Some("departure"),
            "Départ de Baro Ki’Teer",
            Some(baro["location"].as_str().unwrap_or("Relais").to_owned()),
        );
    }
    for row in super::rows(&snapshot["cycles"]) {
        add(
            row,
            "cycle",
            row["name"].as_str(),
            "Fin de cycle",
            row["name"].as_str().map(str::to_owned),
        );
    }
    for row in super::rows(&snapshot["fissures"]) {
        add(
            row,
            "fissure",
            row["id"].as_str(),
            "Fin de fissure",
            Some(format!(
                "{} · {} · {}",
                row["tier"].as_str().unwrap_or_default(),
                row["mission"].as_str().unwrap_or_default(),
                row["node"].as_str().unwrap_or_default(),
            )),
        );
    }
    if let Ok(mut state) = EXPIRATIONS.lock() {
        state.observe(source, active, now);
    }
}

#[tauri::command]
pub(crate) async fn notify_world_expiration(
    app: tauri::AppHandle,
    kind: String,
    id: String,
    end: i64,
    minutes: i64,
) -> Result<bool, String> {
    if !matches!(kind.as_str(), "cycle" | "baro" | "fissure")
        || id.is_empty()
        || id.len() > 256
        || ![3, 5, 15, 30, 60].contains(&minutes)
    {
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
        let entry = Occurrence {
            id: format!("{kind}:{id}"),
            end,
        };
        let result = EXPIRATIONS.lock().map_err(|error| error.to_string())?.take(
            entry,
            now,
            minutes * 60_000,
        );
        let Some((title, body)) = result else {
            return Ok(false);
        };
        let left = (end - now + 59_999) / 60_000;
        app.notification()
            .builder()
            .title(title)
            .body(format!("{body} · dans {left} min"))
            .show()
            .map(|_| true)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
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
    fn expiration_claims_obey_exact_lead_and_discard_superseded_windows() {
        let first = Occurrence {
            id: "cycle:Cetus".into(),
            end: 1000,
        };
        let mut state = Expirations::default();
        state.observe(
            1,
            BTreeMap::from([(first.clone(), ("Cycle", "Cetus".into()))]),
            10,
        );
        assert!(state.take(first.clone(), 899, 100).is_none());
        assert!(state
            .take(
                Occurrence {
                    end: 1001,
                    ..first.clone()
                },
                900,
                100
            )
            .is_none());
        assert!(state.take(first.clone(), 900, 100).is_some());
        assert!(state.take(first.clone(), 901, 100).is_none());
        let next = Occurrence { end: 1200, ..first };
        state.observe(2, BTreeMap::new(), 1000);
        state.observe(
            1,
            BTreeMap::from([(next.clone(), ("Cycle", "Cetus".into()))]),
            1000,
        );
        assert!(state.take(next.clone(), 1150, 100).is_none());
        state.observe(
            3,
            BTreeMap::from([(next.clone(), ("Cycle", "Cetus".into()))]),
            1150,
        );
        assert!(state.take(next.clone(), 1200, 100).is_none());
        assert!(state.take(next, 1199, 100).is_some());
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
