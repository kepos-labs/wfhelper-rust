use super::ledger;
use chrono::{DateTime, Local, NaiveDate, TimeZone};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use wfhelper_rust::stats::{DailyStats, StatsHistory};

type Counts = BTreeMap<String, u64>;
type Stamp = Option<(u64, SystemTime, Option<SystemTime>)>;

struct Cache {
    path: PathBuf,
    stamp: Stamp,
    ledger_revision: usize,
    today: NaiveDate,
    utc_offset: i32,
    counts: Counts,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn counts(path: &Path, timezone: &impl TimeZone, today: NaiveDate) -> Result<Counts, String> {
    let events = ledger::read(path)?;
    let mut counts = Counts::new();
    for (row, trade) in events.rows.into_iter().zip(events.trades) {
        if row["source"] != "live" {
            continue;
        }
        let Ok(at) = DateTime::parse_from_rfc3339(&trade.date) else {
            return Err("Horodatage d’échange invalide.".into());
        };
        let day = at.with_timezone(timezone).date_naive();
        if day <= today {
            *counts.entry(day.to_string()).or_default() += 1;
        }
    }
    Ok(counts)
}

fn stamp(path: &Path) -> Result<Stamp, String> {
    match path.metadata() {
        Ok(meta) => Ok(Some((
            meta.len(),
            meta.modified()
                .map_err(|_| "Date du registre indisponible.")?,
            meta.created().ok(),
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Lecture du registre impossible.".into()),
    }
}

pub(super) fn live_counts(path: &Path) -> Result<Counts, String> {
    let current = Local::now();
    let today = current.date_naive();
    let utc_offset = current.offset().local_minus_utc();
    let revision = ledger::revision();
    let before = stamp(path)?;
    let mut cache = CACHE
        .lock()
        .map_err(|_| "Relevé des échanges temporairement indisponible.")?;
    if let Some(entry) = cache.as_ref().filter(|entry| {
        entry.path == path
            && entry.stamp == before
            && entry.ledger_revision == revision
            && entry.today == today
            && entry.utc_offset == utc_offset
    }) {
        return Ok(entry.counts.clone());
    }
    let counts = counts(path, &Local, today)?;
    if before != stamp(path)? || revision != ledger::revision() {
        return Err("Registre en cours de mise à jour.".into());
    }
    *cache = Some(Cache {
        path: path.to_owned(),
        stamp: before,
        ledger_revision: revision,
        today,
        utc_offset,
        counts: counts.clone(),
    });
    Ok(counts)
}

pub(super) fn merge(history: &mut StatsHistory, counts: Counts) {
    if counts.is_empty() {
        return;
    }
    let mut dates = std::mem::take(&mut history.entries)
        .into_iter()
        .map(|day| (day.date.clone(), day))
        .collect::<BTreeMap<_, _>>();
    for (date, trades) in counts {
        dates
            .entry(date.clone())
            .and_modify(|day| day.daily_trades = Some(trades))
            .or_insert_with(|| DailyStats {
                date,
                daily_trades: Some(trades),
                relics_opened: None,
                days_played: 0,
                resources: BTreeMap::new(),
            });
    }
    history.entries = dates.into_values().collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;
    use wfhelper_rust::stats::{DayBasis, ResourceDay};

    #[test]
    fn only_durable_live_events_are_counted_by_original_local_date() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("ledger.json");
        let event = |id, source: Option<&str>, date| {
            json!({
                "id": id, "source": source, "date": date, "type":"sale", "platChange":25, "items":[]
            })
        };
        let bytes = serde_json::to_vec(&[
            event("live-a", Some("live"), "2026-01-02T22:59:00Z"),
            event("live-b", Some("live"), "2026-01-02T23:01:00Z"),
            event("gdpr", Some("gdpr"), "2026-01-02T23:05:00Z"),
            event("legacy", None, "2026-01-03T11:00:00Z"),
            event("future", Some("live"), "2026-01-04T11:00:00Z"),
        ])
        .unwrap();
        let offset = FixedOffset::east_opt(3600).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 1, 3).unwrap();
        assert!(counts(&path, &offset, today).unwrap().is_empty());
        assert_eq!(ledger::import(&path, &bytes).unwrap().added, 5);
        assert_eq!(ledger::import(&path, &bytes).unwrap().duplicates, 5);
        ledger::edit(&path, "live-b", &json!({"platChange": 0})).unwrap();
        assert_eq!(
            counts(&path, &offset, today).unwrap(),
            BTreeMap::from([("2026-01-02".into(), 1), ("2026-01-03".into(), 1),])
        );
        std::fs::write(&path, b"{truncated").unwrap();
        assert!(counts(&path, &offset, today).is_err());
    }

    #[test]
    fn merging_preserves_inventory_and_never_creates_inventory_or_zero_for_unobserved_days() {
        let mut history = StatsHistory {
            basis: DayBasis::Local,
            entries: vec![DailyStats {
                date: "2026-01-03".into(),
                daily_trades: None,
                relics_opened: Some(0),
                days_played: 1,
                resources: BTreeMap::from([(
                    "plat".into(),
                    ResourceDay {
                        delta: -1,
                        balance: Some(0),
                    },
                )]),
            }],
        };
        merge(
            &mut history,
            BTreeMap::from([("2026-01-02".into(), 2), ("2026-01-03".into(), 3)]),
        );
        assert_eq!(history.entries.len(), 2);
        assert_eq!(history.entries[0].daily_trades, Some(2));
        assert_eq!(history.entries[0].days_played, 0);
        assert_eq!(history.entries[0].relics_opened, None);
        assert!(history.entries[0].resources.is_empty());
        assert_eq!(history.entries[1].daily_trades, Some(3));
        assert_eq!(history.entries[1].relics_opened, Some(0));
        assert_eq!(history.entries[1].resources["plat"].balance, Some(0));
    }
}
