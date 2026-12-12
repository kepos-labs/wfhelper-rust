//! Daily history from WFHelper and AlecaFrame exports.

use serde_json::Value;
use std::collections::BTreeMap;

const LEGACY_FIELDS: &[(&str, &str, &str)] = &[
    ("plat", "platDelta", "absPlat"),
    ("credits", "creditsDelta", "absCredits"),
    ("endo", "endoDelta", "absEndo"),
    ("ducats", "ducatsDelta", "absDucats"),
    ("aya", "ayaDelta", "absAya"),
    ("vitus", "vitusDelta", "absVitus"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DayBasis {
    LegacyUtc,
    /// Version 2 uses local keys for new entries. Older migrated keys stay as written.
    Local,
}

#[derive(Clone, Debug)]
pub struct StatsHistory {
    pub basis: DayBasis,
    pub entries: Vec<DailyStats>,
}

#[derive(Clone, Debug)]
pub struct DailyStats {
    pub date: String,
    pub relics_opened: Option<u64>,
    pub days_played: u64,
    pub daily_trades: Option<u64>,
    pub resources: BTreeMap<String, ResourceDay>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceDay {
    pub delta: i64,
    pub balance: Option<u64>,
}

fn valid_date(date: &str) -> bool {
    let b = date.as_bytes();
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || ![&b[..4], &b[5..7], &b[8..]]
            .into_iter()
            .flatten()
            .all(u8::is_ascii_digit)
    {
        return false;
    }
    let number = |bytes: &[u8]| {
        bytes
            .iter()
            .fold(0_u32, |value, &digit| value * 10 + u32::from(digit - b'0'))
    };
    let year = number(&b[..4]);
    let month = number(&b[5..7]);
    let day = number(&b[8..]);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    year != 0 && (1..=max_day).contains(&day)
}

fn read_u64(value: &Value, key: &str) -> Result<Option<u64>, String> {
    value
        .get(key)
        .map(|field| {
            field
                .as_u64()
                .ok_or_else(|| format!("{key} doit être un entier positif ou nul"))
        })
        .transpose()
}

fn read_i64(value: &Value, key: &str) -> Result<Option<i64>, String> {
    value
        .get(key)
        .map(|field| {
            field
                .as_i64()
                .ok_or_else(|| format!("{key} doit être un entier signé"))
        })
        .transpose()
}

fn parse_day(entry: &Value) -> Result<DailyStats, String> {
    let date = entry["date"]
        .as_str()
        .filter(|date| valid_date(date))
        .ok_or("Date de statistiques invalide")?;
    let days_played = read_u64(entry, "daysPlayed")?.unwrap_or(1);
    if days_played > 1 {
        return Err("daysPlayed doit valoir 0 ou 1".into());
    }
    if read_u64(entry, "resourcesVersion")?.is_some_and(|version| version != 1) {
        return Err("Version des ressources non prise en charge".into());
    }
    let mut resources = BTreeMap::new();
    if let Some(raw) = entry.get("resources") {
        for (resource, reading) in raw.as_object().ok_or("resources doit être un objet")? {
            if resource.is_empty() {
                return Err("Identifiant de ressource vide".into());
            }
            let delta =
                read_i64(reading, "delta")?.ok_or("Une ressource doit contenir son delta")?;
            let balance = read_u64(reading, "abs")?;
            resources.insert(resource.clone(), ResourceDay { delta, balance });
        }
    }
    for &(id, delta_key, balance_key) in LEGACY_FIELDS {
        if resources.contains_key(id) {
            continue;
        }
        let delta = read_i64(entry, delta_key)?.unwrap_or(0);
        let balance = read_u64(entry, balance_key)?;
        resources.insert(id.to_owned(), ResourceDay { delta, balance });
    }
    Ok(DailyStats {
        date: date.to_owned(),
        relics_opened: read_u64(entry, "relicsOpened")?,
        days_played,
        daily_trades: read_u64(entry, "dailyTrades")?,
        resources,
    })
}

fn has_aleca_fields(row: &Value) -> bool {
    row.get("platGain").is_some()
        || row.get("relicOpened").is_some()
        || row["trades"].is_number()
        || LEGACY_FIELDS
            .iter()
            .any(|(id, _, _)| row.get(*id).is_some())
}

fn has_daily_fields(row: &Value) -> bool {
    has_aleca_fields(row)
        || ["dailyTrades", "relicsOpened", "daysPlayed", "resources"]
            .iter()
            .any(|key| row.get(key).is_some())
        || LEGACY_FIELDS
            .iter()
            .any(|(_, delta, abs)| row.get(*delta).is_some() || row.get(*abs).is_some())
}

fn aleca_rows(value: &Value) -> Option<&[Value]> {
    // An explicit WFHelper envelope must always go through its strict validator.
    if value.get("entries").is_some() || value.get("schemaVersion").is_some() {
        return None;
    }
    if let Some(rows) = value.as_array() {
        // Bare arrays are also the legacy UTC format. Keep those semantics
        // unless an AlecaFrame field actually identifies a different format.
        return rows
            .iter()
            .any(|row| {
                has_aleca_fields(row)
                    || ((row["ts"].is_string()
                        || row["date"].as_str().is_some_and(|s| s.contains('T')))
                        && has_daily_fields(row))
            })
            .then_some(rows);
    }
    ["generalDataPoints", "history", "data"]
        .iter()
        .find_map(|key| value.get(key)?.as_array().map(Vec::as_slice))
}

// Electron 06fa6897 normalizeAlecaFrameStats reads adjacent balances in file
// order, before importHistory sorts the days and keeps the last row of each day.
fn parse_aleca(rows: &[Value]) -> Result<StatsHistory, String> {
    if rows.len() > 10_000 {
        return Err("Historique AlecaFrame supérieur à 10 000 relevés".into());
    }
    let mut days = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        if !has_daily_fields(row) {
            continue;
        }
        let Some(date) = row["ts"]
            .as_str()
            .or_else(|| row["date"].as_str())
            .and_then(|ts| ts.get(..10))
            .filter(|date| valid_date(date))
        else {
            continue;
        };
        let field = |key: &str| row.get(key).filter(|v| !v.is_null());
        let mut day = serde_json::json!({"date": date});
        for key in ["resourcesVersion", "resources", "daysPlayed"] {
            if let Some(field) = row.get(key) {
                day[key] = field.clone();
            }
        }
        for (target, aliases) in [
            ("dailyTrades", ["trades", "dailyTrades"]),
            ("relicsOpened", ["relicsOpened", "relicOpened"]),
        ] {
            if let Some(count) = aliases.into_iter().find_map(field) {
                day[target] = count.clone();
            }
        }
        for &(id, delta_key, balance_key) in LEGACY_FIELDS {
            let current = field(id);
            if let Some(balance) = field(balance_key).or(current) {
                day[balance_key] = balance.clone();
            }
            let gain = if id == "plat" {
                field("platGain")
            } else {
                None
            };
            if let Some(delta) = gain.or_else(|| field(delta_key)) {
                day[delta_key] = delta.clone();
            } else if let (Some(now), Some(previous)) = (
                current.and_then(Value::as_u64),
                index.checked_sub(1).and_then(|i| rows[i][id].as_u64()),
            ) {
                let delta = i64::try_from(i128::from(now) - i128::from(previous))
                    .map_err(|_| format!("Jour {} · variation de {id} hors limites", index + 1))?;
                day[delta_key] = delta.into();
            }
        }
        let entry = parse_day(&day).map_err(|error| format!("Jour {} · {error}", index + 1))?;
        days.insert(date, entry);
    }
    if days.is_empty() {
        return Err("Aucun relevé statistique AlecaFrame valide".into());
    }
    Ok(StatsHistory {
        basis: DayBasis::Local,
        entries: days.into_values().collect(),
    })
}

/// Parse the legacy array or versioned envelope without moving recorded day keys.
pub fn parse(value: &Value) -> Result<StatsHistory, String> {
    if let Some(rows) = aleca_rows(value) {
        return parse_aleca(rows);
    }
    let (basis, entries) = if let Some(entries) = value.as_array() {
        (DayBasis::LegacyUtc, entries)
    } else {
        let basis = match read_u64(value, "schemaVersion")?.unwrap_or(1) {
            1 => DayBasis::LegacyUtc,
            2 => DayBasis::Local,
            _ => return Err("Version de l’historique non prise en charge".into()),
        };
        let entries = value["entries"]
            .as_array()
            .ok_or("entries doit être une liste")?;
        (basis, entries)
    };
    let mut days = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        days.push(parse_day(entry).map_err(|error| format!("Jour {} · {error}", index + 1))?);
    }
    days.sort_unstable_by(|a, b| a.date.cmp(&b.date));
    if days.windows(2).any(|pair| pair[0].date == pair[1].date) {
        return Err("Plusieurs relevés portent la même date".into());
    }
    Ok(StatsHistory {
        basis,
        entries: days,
    })
}

pub fn resource_label(id: &str) -> &str {
    match id {
        "plat" => "Platine",
        "ducats" => "Ducats",
        "aya" => "Aya",
        "credits" => "Crédits",
        "endo" => "Endo",
        "vitus" => "Essence de Vitus",
        "kuva" => "Kuva",
        "regalAya" => "Aya royal",
        "voidTraces" => "Vestiges du Néant",
        "steelEssence" => "Essence d’acier",
        "rivenSliver" => "Fragment de Riven",
        "vosfor" => "Vosfor",
        "nitain" => "Extrait de Nitain",
        "forma" => "Forma",
        "argonCrystal" => "Cristal d’argon",
        "orokinCell" => "Cellule Orokin",
        "tellurium" => "Tellure",
        "somaticFibers" => "Fibres somatiques",
        "hexenon" => "Hexenon",
        "narmerIsoplast" => "Isoplaste Narmer",
        "cetusWisp" => "Feu follet de Cetus",
        "pathosClamp" => "Pince de Pathos",
        _ => id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn legacy_keys_keep_utc_dates_balances_and_signed_deltas() {
        let history = parse(&json!([
            {"date": "2024-03-01", "platDelta": 12, "absPlat": 9007199254740993_u64},
            {"date": "2024-02-29", "creditsDelta": -50, "absCredits": 0}
        ]))
        .unwrap();
        assert_eq!(history.basis, DayBasis::LegacyUtc);
        assert_eq!(history.entries[0].date, "2024-02-29");
        assert_eq!(
            history.entries[0].resources["credits"],
            ResourceDay {
                delta: -50,
                balance: Some(0)
            }
        );
        assert_eq!(history.entries[0].days_played, 1);
        assert_eq!(
            history.entries[1].resources["plat"].balance,
            Some(9_007_199_254_740_993)
        );
        assert!(!history.entries[1].resources.contains_key("kuva"));
    }

    #[test]
    fn local_schema_prefers_the_resource_map_without_erasing_legacy_readings() {
        let history = parse(&json!({"schemaVersion": 2, "entries": [{
            "date": "2026-03-29", "daysPlayed": 0, "dailyTrades": 4,
            "relicsOpened": 7, "platDelta": 1, "absPlat": 10, "absDucats": 150,
            "resourcesVersion": 1, "resources": {"plat": {"delta": -9}, "kuva": {"delta": 25, "abs": 125},
                "future": {"delta": 0}}
        }]})).unwrap();
        assert_eq!(history.basis, DayBasis::Local);
        let day = &history.entries[0];
        assert_eq!(day.date, "2026-03-29");
        assert_eq!(day.days_played, 0);
        assert_eq!(day.daily_trades, Some(4));
        assert_eq!(day.relics_opened, Some(7));
        assert_eq!(
            day.resources["plat"],
            ResourceDay {
                delta: -9,
                balance: None
            }
        );
        assert_eq!(
            day.resources["kuva"],
            ResourceDay {
                delta: 25,
                balance: Some(125)
            }
        );
        assert_eq!(
            day.resources["ducats"],
            ResourceDay {
                delta: 0,
                balance: Some(150)
            }
        );
        assert!(day.resources.contains_key("future"));
    }

    #[test]
    fn aleca_preserves_calendar_dates_and_prefers_reported_gains_over_balance_changes() {
        let rows = json!([
            {"ts":"2026-12-06T23:15:00-03:00","plat":100,"credits":30,"endo":0,"trades":0},
            {"ts":"2026-12-07T01:00:00+02:00","plat":125,"absPlat":127,"platGain":-8,
             "platDelta":25,"credits":10,"relicOpened":2,"trades":1,"dailyTrades":9},
            {"date":"2026-12-08","plat":130,"credits":0,"endo":40}
        ]);
        for value in [
            rows.clone(),
            json!({"generalDataPoints":rows}),
            json!({"history":rows}),
            json!({"data":rows}),
        ] {
            let history = parse(&value).unwrap();
            assert_eq!(history.basis, DayBasis::Local);
            assert_eq!(history.entries.len(), 3);
            let first = &history.entries[0];
            assert_eq!(first.date, "2026-12-06");
            assert_eq!(
                first.resources["plat"],
                ResourceDay {
                    delta: 0,
                    balance: Some(100)
                }
            );
            assert_eq!(first.daily_trades, Some(0));
            let second = &history.entries[1];
            assert_eq!(
                second.resources["plat"],
                ResourceDay {
                    delta: -8,
                    balance: Some(127)
                }
            );
            assert_eq!(second.resources["credits"].delta, -20);
            assert_eq!(second.relics_opened, Some(2));
            assert_eq!(second.daily_trades, Some(1));
            assert_eq!(second.resources["endo"].balance, None);
            let last = &history.entries[2];
            assert_eq!(last.resources["credits"].balance, Some(0));
            assert_eq!(last.resources["plat"].delta, 5);
            assert_eq!(last.resources["endo"].delta, 0);
        }
    }

    #[test]
    fn aleca_timestamped_deltas_keep_the_last_entry_per_day_without_accepting_trade_lists() {
        let rows = json!([
            {"ts":"2026-02-29T00:00:00Z","platDelta":100},
            {"ts":"2026-03-01T10:00:00Z","platDelta":20},
            {"ts":"2026-03-01T15:00:00Z","platDelta":-5,"absPlat":0}
        ]);
        let history = parse(&rows).unwrap();
        assert_eq!(history.entries.len(), 1);
        assert_eq!(
            history.entries[0].resources["plat"],
            ResourceDay {
                delta: -5,
                balance: Some(0)
            }
        );
        assert!(parse(&json!([{"ts":"2026-03-01T10:00:00Z","type":1,"totalPlat":5}])).is_err());
        assert!(parse(&json!({"data":[{"date":"2026-03-01","unrelated":5}]})).is_err());
    }

    #[test]
    fn aleca_rejects_empty_or_oversized_exports_and_never_wraps_deltas() {
        for value in [
            json!({"generalDataPoints":[]}),
            json!({"generalDataPoints":[{"ts":"2026-02-29","plat":25}]}),
            json!({"generalDataPoints":[{"ts":"2026-12-06","credits":0},{"ts":"2026-12-07","credits":u64::MAX}]}),
            json!({"generalDataPoints":vec![json!({"ts":"2026-12-06","plat":1}); 10_001]}),
            json!({"entries":null,"generalDataPoints":[{"ts":"2026-12-06","plat":1}]}),
        ] {
            assert!(parse(&value).is_err());
        }
    }

    #[test]
    fn refuses_ambiguous_dates_and_unrecognized_or_invalid_histories() {
        for invalid in [
            json!({"schemaVersion":3,"entries":[]}),
            json!({"entries":null}),
            json!([{"date":"2026-02-29"}]),
            json!([{"date":"2024-2-29"}]),
            json!([{"date":"2024-02-29","daysPlayed":3}]),
            json!([{"date":"2024-02-29","dailyTrades":-1}]),
            json!([{"date":"2024-02-29","absPlat":-1}]),
            json!([{"date":"2024-02-29","platDelta":1.5}]),
            json!([{"date":"2024-02-29","resourcesVersion":2,"resources":{}}]),
            json!([{"date":"2024-02-29"},{"date":"2024-02-29"}]),
        ] {
            assert!(parse(&invalid).is_err(), "{invalid}");
        }
        assert!(parse(&json!({"schemaVersion":1,"entries":[]}))
            .unwrap()
            .entries
            .is_empty());
    }
}
