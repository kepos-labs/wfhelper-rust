use crate::{history_view::follow, item_name};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

#[path = "activity_timings.rs"]
mod timings;

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_RECORDS: usize = 10_000;

fn timestamp(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .filter(|ms| *ms > 0 && *ms < 253_402_300_800_000)
}

fn reward_name(id: &str) -> String {
    let name = item_name(id);
    if name != "Blueprint" { return name.to_owned(); }
    static PRODUCTS: std::sync::LazyLock<Vec<(&str, &str)>> = std::sync::LazyLock::new(|| {
        include_str!("item_catalog/blueprint-products.tsv").lines()
            .filter_map(|line| line.split_once('\t')).collect()
    });
    match PRODUCTS.binary_search_by_key(&id, |(key, _)| *key) {
        Ok(index) => format!("Schéma · {}", item_name(PRODUCTS[index].1)),
        Err(_) => format!("Schéma · {}", id.rsplit('/').next().unwrap_or(id)),
    }
}

fn mission(row: &Value, names: &[Value]) -> Option<Value> {
    let id = row["id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 64)?;
    let ended = timestamp(&row["endedAt"])?;
    let count = row["missionCount"].as_u64().filter(|count| *count > 0)?;
    let credits = row["credits"].as_u64()?;
    let endo = row["endo"].as_u64()?;
    let items = row["items"]
        .as_array()
        .filter(|items| items.len() <= 10_000 && items.len() % 2 == 0)?;
    let mut rewards = BTreeMap::<&str, u64>::new();
    for pair in items.chunks_exact(2) {
        let index = usize::try_from(pair[0].as_u64()?).ok()?;
        let name = names
            .get(index)?
            .as_str()
            .filter(|name| name.starts_with('/') && name.len() <= 256)?;
        let quantity = pair[1].as_u64().filter(|count| *count > 0)?;
        let total = rewards.entry(name).or_default();
        *total = total.checked_add(quantity)?;
    }
    let items: Vec<_> = rewards.into_iter().map(|(key, quantity)|
        json!({"key": key, "name": reward_name(key), "quantity": quantity.to_string()})).collect();
    Some(json!({
        "id": id, "date": ended, "count": count.to_string(),
        "node": row["node"].as_str().filter(|node| node.len() <= 64),
        "type": row["missionType"].as_str().filter(|kind| kind.starts_with("MT_") && kind.len() <= 43),
        "credits": credits.to_string(), "endo": endo.to_string(), "items": items
    }))
}

fn run_tags(row: &Value) -> Vec<String> {
    let mut seen = HashSet::new();
    row["tags"].as_array().into_iter().flatten().filter_map(|entry| {
        let raw = entry.as_str()?;
        let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let tag = normalized.chars().take(32).collect::<String>().trim_end().to_owned();
        (!tag.is_empty() && !tag.chars().any(char::is_control) && seen.insert(tag.to_lowercase()))
            .then_some(tag)
    }).take(12).collect()
}

// Only project the numeric series used by the arbitration panels. In particular,
// never forward arbitrary source fields, player names or world coordinates.
fn arbitration_stats(raw: &Value) -> Option<Value> {
    let mut stats = serde_json::Map::new();
    let valid = |v: &Value| v.as_f64().is_some_and(|n| (0.0..=1.0e12).contains(&n));
    for key in ["avgDroneIntervalSec", "expectedVitusMean", "expectedVitusStd",
        "vitusPerMin", "preciseStartSec", "lastActivitySec", "wavesPerRotation"] {
        if valid(&raw[key]) {
            stats.insert(key.into(), raw[key].clone());
        }
    }
    for key in ["droneTimestamps", "rewardTimestamps", "rotationSaturationPct"] {
        let Some(series) = raw[key].as_array() else { continue };
        let limit = if key == "droneTimestamps" { 100_000 } else { 10_000 };
        if series.len() > limit || !series.iter().all(valid) { continue; }
        let valid_series = if key == "rotationSaturationPct" {
            series.iter().all(|n| n.as_f64().is_some_and(|p| p <= 100.0))
        } else {
            series.windows(2).all(|pair| pair[0].as_f64() <= pair[1].as_f64())
        };
        if valid_series {
            stats.insert(key.into(), raw[key].clone());
        }
    }
    for (key, fields) in [
        ("waves", &["index", "durationSec"][..]),
        ("saturationBuckets", &["minCount", "seconds"][..]),
        ("pauseIntervals", &["start", "end"][..]),
        ("idleIntervals", &["start", "end"][..]),
    ] {
        let Some(rows) = raw[key].as_array() else { continue };
        if rows.len() > 10_000 { continue; }
        let projected: Option<Vec<_>> = rows.iter().map(|row| {
            let mut item = json!({});
            for &field in fields {
                if !valid(&row[field]) { return None; }
                item[field] = row[field].clone();
            }
            if key == "saturationBuckets" {
                row["minCount"].as_u64()?;
                if row["pct"].as_f64().is_some_and(|pct| (0.0..=100.0).contains(&pct)) { item["pct"] = row["pct"].clone(); }
            } else if key == "waves" {
                if row["saturationPct"].as_f64().is_some_and(|pct| (0.0..=100.0).contains(&pct)) { item["saturationPct"] = row["saturationPct"].clone(); }
            } else if row["end"].as_f64()? < row["start"].as_f64()? {
                return None;
            }
            Some(item)
        }).collect();
        if let Some(items) = projected { stats.insert(key.into(), Value::Array(items)); }
    }
    (!stats.is_empty()).then_some(Value::Object(stats))
}

fn run(row: &Value, kind: &str) -> Option<Value> {
    let id = row["id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 64)?;
    let arb = kind == "arbitrations";
    let duplicate = row["duplicateOf"].is_string();
    let started = timestamp(&row["startedAt"])?;
    let duration = row["durationSec"]
        .as_f64()
        .filter(|seconds| *seconds >= 0.0 && *seconds <= 86400.0 * 7.0)?;
    if (arb && !row["rotations"].is_u64()) || (!arb && !row["phases"].is_array()) {
        return None;
    }
    let label = if arb {
        row["node"]
            .as_str()
            .filter(|s| s.len() <= 160)
            .unwrap_or("Arbitrage")
    } else {
        "Profit-Taker"
    };
    let detail = if arb {
        Value::Null
    } else {
        timings::profit_taker(row, duration, started)
    };
    let squad_size = row["players"].as_array().and_then(|players| {
        let distinct = players
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_lowercase)
            .collect::<HashSet<_>>();
        (1..=4).contains(&distinct.len()).then_some(distinct.len())
    });
    Some(json!({
        "id": id, "date": started, "duration": duration, "label": label,
        "type": row["missionType"].as_str().filter(|kind| kind.len() <= 64),
        "rotations": row["rotations"].as_u64(), "drones": row["drones"].as_u64(),
        "vitus": row["vitusActual"].as_u64(), "complete": row["complete"].as_bool(),
        "aborted": row["aborted"].as_bool(), "bugged": row["bugged"].as_bool(),
        "phase_count": row["phases"].as_array().map(Vec::len),
        "timings": detail, "enemies": row["totalEnemies"].as_u64(), "squad_size": squad_size,
        "stats": if arb { arbitration_stats(&row["stats"]) } else { None },
        "truncated": row["endReason"] == "log-truncated", "duplicate": duplicate,
        "source": row["source"].as_str().filter(|source| matches!(*source, "live" | "imported")),
        "tags": run_tags(row)
    }))
}

fn parse(content: &str, kind: &str) -> Result<Value, String> {
    let source: Value = serde_json::from_str(content.trim_start_matches('\u{feff}'))
        .map_err(|error| error.to_string())?;
    let (entries, names) = match kind {
        "missions" if source["version"] == 2 => (
            source["missions"].as_array(),
            Some(
                source["names"]
                    .as_array()
                    .ok_or("Table des noms de récompenses absente.")?,
            ),
        ),
        "arbitrations" | "profit-taker" if source["schemaVersion"] == 1 => {
            (source["runs"].as_array(), None)
        }
        _ => return Err("Format ou version d’historique WFHelper non reconnu.".into()),
    };
    let entries = entries.ok_or("Liste des parties absente.")?;
    if entries.len() > MAX_RECORDS {
        return Err("Historique supérieur à 10 000 entrées.".into());
    }
    let mut seen = HashSet::new();
    let mut records: Vec<_> = entries
        .iter()
        .filter_map(|row| match names {
            Some(names) => mission(row, names),
            None => run(row, kind),
        })
        .filter(|row| seen.insert(row["id"].as_str().unwrap_or_default().to_owned()))
        .collect();
    if !entries.is_empty() && records.is_empty() {
        return Err("Aucune entrée valide dans cet historique.".into());
    }
    records.sort_by_key(|row| std::cmp::Reverse(row["date"].as_u64()));
    Ok(json!({"skipped": entries.len() - records.len(), "rows": records}))
}

#[tauri::command]
pub(crate) async fn import_activity(content: String, kind: String) -> Result<Value, String> {
    if content.len() > MAX_BYTES {
        return Err("Historique supérieur à 32 Mio.".into());
    }
    tauri::async_runtime::spawn_blocking(move || parse(&content, &kind))
        .await
        .map_err(|error| error.to_string())?
}

fn parse_missions(content: &str) -> Result<Value, String> {
    parse(content, "missions")
}

fn parse_arbitrations(content: &str) -> Result<Value, String> {
    parse(content, "arbitrations")
}

fn parse_profit_taker(content: &str) -> Result<Value, String> {
    parse(content, "profit-taker")
}

static MISSION_FOLLOW: Mutex<follow::Follow> = Mutex::new(follow::Follow::new());
static ARBITRATION_FOLLOW: Mutex<follow::Follow> = Mutex::new(follow::Follow::new());
static PROFIT_TAKER_FOLLOW: Mutex<follow::Follow> = Mutex::new(follow::Follow::new());

type Parser = fn(&str) -> Result<Value, String>;
type ActivitySource = (&'static Mutex<follow::Follow>, Parser, &'static str);

fn activity_source(kind: &str) -> Result<ActivitySource, String> {
    match kind {
        "missions" => Ok((
            &MISSION_FOLLOW,
            parse_missions,
            "Choisir mission-history.json",
        )),
        "arbitrations" => Ok((
            &ARBITRATION_FOLLOW,
            parse_arbitrations,
            "Choisir arbi-runs.json",
        )),
        "profit-taker" => Ok((
            &PROFIT_TAKER_FOLLOW,
            parse_profit_taker,
            "Choisir pt-runs.json",
        )),
        _ => Err("Type d’historique non reconnu.".into()),
    }
}

#[tauri::command]
pub(crate) async fn choose_activity_source(
    window: tauri::WebviewWindow,
    kind: String,
) -> Result<Option<Value>, String> {
    let (source, parse, title) = activity_source(&kind)?;
    follow::choose(window, source, title, parse).await
}

#[tauri::command]
pub(crate) async fn poll_activity_source(
    kind: String,
    seen: Option<u32>,
) -> Result<Option<Value>, String> {
    let (source, parse, _) = activity_source(&kind)?;
    follow::poll(source, seen, parse).await
}

#[tauri::command]
pub(crate) fn stop_activity_source(kind: String) -> Result<(), String> {
    let (source, _, _) = activity_source(&kind)?;
    follow::stop(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn mission_rewards_expand_indexes_without_duplicate_missions_or_precision_loss() {
        let good = json!({"id":"fixture","endedAt":1767390000000u64,"missionCount":1,"credits":3,"endo":0,"items":[0,9007199254740993u64,0,2]});
        let mut bad = good.clone();
        bad["id"] = json!("invalid");
        bad["items"] = json!([8, 1]);
        let payload =
            json!({"version":2,"names":["/Lotus/Items/Test"],"missions":[good.clone(),bad,good]});
        let parsed = parse(&payload.to_string(), "missions").unwrap();
        assert_eq!(parsed["skipped"], 2);
        assert_eq!(
            parsed["rows"][0]["items"][0]["quantity"],
            "9007199254740995"
        );
        assert!(parse(&payload.to_string(), "profit-taker").is_err());
    }

    #[test]
    fn following_a_mission_file_preserves_the_last_valid_snapshot_during_rewrites() {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        std::fs::create_dir_all(&parent).unwrap();
        let path = parent.join(format!("mission-follow-test-{}.json", std::process::id()));
        // The scratch JSON is outside real WFHelper data and is removed even if a check panics.
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let path = Scratch(path);
        let initial = r#"{"version":2,"names":[],"missions":[]}"#;
        std::fs::write(&path.0, initial).unwrap();
        let mut source = follow::Source::open(path.0.clone(), 42, parse_missions).unwrap();
        assert!(!source.refresh(parse_missions).unwrap());
        assert!(source.report(Some(42), None)["snapshot"].is_null());

        std::fs::write(&path.0, r#"{"version":2"#).unwrap();
        assert!(source.refresh(parse_missions).is_err());
        assert_eq!(source.snapshot["rows"], json!([]));

        let next = r#"{"version":2,"names":[],"missions":[{"id":"fixture","endedAt":1767390000000,"missionCount":1,"credits":3,"endo":0,"items":[]}]}"#;
        std::fs::write(&path.0, next).unwrap();
        assert!(source.refresh(parse_missions).unwrap());
        assert_eq!(source.snapshot["rows"][0]["id"], "fixture");
        assert!(!source.refresh(parse_missions).unwrap());
        assert_eq!(std::fs::read_to_string(&path.0).unwrap(), next);
    }

    #[test]
    fn run_types_keep_independent_sources_and_reject_the_other_runs_shape() {
        let (arbitrations, parse_arbitrations, _) = activity_source("arbitrations").unwrap();
        let (profit_taker, parse_profit_taker, _) = activity_source("profit-taker").unwrap();
        assert!(!std::ptr::eq(arbitrations, profit_taker));
        let arbitration = r#"{"schemaVersion":1,"runs":[{"id":"arbi","startedAt":1767390000000,"durationSec":5,"rotations":0}]}"#;
        let pt = r#"{"schemaVersion":1,"runs":[{"id":"pt","startedAt":1767390000000,"durationSec":5,"phases":[]}]}"#;
        assert_eq!(
            parse_arbitrations(arbitration).unwrap()["rows"][0]["id"],
            "arbi"
        );
        assert_eq!(parse_profit_taker(pt).unwrap()["rows"][0]["id"], "pt");
        assert!(parse_profit_taker(arbitration).is_err());
        assert!(parse_arbitrations(pt).is_err());
        assert!(activity_source("unexpected").is_err());
    }

    #[test]
    fn mission_blueprints_identify_the_product_while_preserving_the_filter_key() {
        let names = json!(["/Lotus/Types/Recipes/Components/FormaBlueprint",
            "/Lotus/Types/Recipes/Components/UmbraFormaBlueprint"]);
        let row = mission(&json!({"id":"forma","endedAt":1767390000000u64,"missionCount":1,
            "credits":0,"endo":0,"items":[0,1,1,1]}), names.as_array().unwrap()).unwrap();
        let items = &row["items"];
        assert_eq!(items[0]["key"], names[0]);
        assert_eq!(items[1]["key"], names[1]);
        assert_eq!(items[0]["name"], "Schéma · Forma");
        assert!(items[1]["name"].as_str().unwrap().contains("Umbra"));
    }

    #[test]
    fn arbitration_series_preserve_zero_and_known_empty_without_forwarding_private_fields() {
        let stats = arbitration_stats(&json!({
            "expectedVitusMean": 0, "pauseIntervals": [], "droneTimestamps": [1,2,3],
            "idleIntervals": [{"start":4,"end":2}], "players":["private"],
            "rotationSaturationPct":[110], "rewardTimestamps":[10,5],
            "waves":[{"index":1,"durationSec":7,"notes":"private","saturationPct":0}],
            "saturationBuckets":[{"minCount":15,"seconds":5,"label":"private"}]
        })).unwrap();
        assert_eq!(stats["expectedVitusMean"], 0);
        assert_eq!(stats["pauseIntervals"], json!([]));
        assert!(stats.get("idleIntervals").is_none());
        assert!(stats.get("rewardTimestamps").is_none());
        assert!(stats.get("rotationSaturationPct").is_none());
        assert_eq!(stats["waves"][0]["saturationPct"], 0);
        assert_eq!(stats["saturationBuckets"][0]["seconds"], 5);
        assert!(!stats.to_string().contains("private"));
        assert!(arbitration_stats(&Value::Null).is_none());
    }

    #[test]
    fn arbitration_rows_keep_confirmed_provenance_and_copy_state_without_private_metadata() {
        let payload = json!({"schemaVersion":1,"runs":[
            {"id":"a","node":"Rhea","startedAt":1767390000000u64,"durationSec":101,"rotations":2,"vitusActual":0,"source":"imported"},
            {"id":"b","node":"Rhea","startedAt":1767390000001u64,"durationSec":101,"rotations":2,"duplicateOf":"a","source":"live","players":["Synthetic"]},
            {"id":"old","node":"Rhea","startedAt":1767390000002u64,"durationSec":100,"rotations":2,"source":"unknown-provider"}
        ]});
        let projected = parse_arbitrations(&payload.to_string()).unwrap();
        let rows = projected["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows[0]["source"].is_null());
        assert_eq!(rows[1]["duplicate"], true);
        assert_eq!(rows[1]["source"], "live");
        assert!(rows[1].get("players").is_none());
        assert!(rows[1].get("duplicateOf").is_none());
        assert_eq!(rows[2]["source"], "imported");
        assert_eq!(rows[2]["vitus"], 0);
    }

    #[test]
    fn run_projection_keeps_profit_taker_duplicate_status_without_private_fields() {
        let payload = json!({"schemaVersion":1,"runs":[
            {"id":"a","startedAt":1767390000000u64,"durationSec":90.25,"phases":[{}],"complete":true,"players":["Player 1"," player 1 ","Player 2",""],"notes":"private","tags":[" Court  terme ","court terme",9,"","Régulier"]},
            {"id":"b","startedAt":1767390000001u64,"durationSec":90.25,"phases":[{}],"duplicateOf":"a"}
        ]});
        let parsed = parse(&payload.to_string(), "profit-taker").unwrap();
        assert_eq!(parsed["skipped"], 0);
        let rows = parsed["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["duplicate"], true);
        assert_eq!(rows[0]["timings"]["exclusion"], "Doublon");
        assert_eq!(rows[1]["duplicate"], false);
        assert_eq!(rows[1]["duration"], 90.25);
        assert_eq!(rows[1]["phase_count"], 1);
        assert_eq!(rows[1]["squad_size"], 2);
        assert_eq!(rows[1]["tags"], json!(["Court terme", "Régulier"]));
        assert!(rows.iter().all(|row| row.get("players").is_none()
            && row.get("notes").is_none() && row.get("duplicateOf").is_none()));
    }
}
