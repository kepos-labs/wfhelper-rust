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
