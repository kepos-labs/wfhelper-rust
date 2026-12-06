use crate::{refresh_inventory, Library};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
    time::UNIX_EPOCH,
};
use tauri::Manager;

const DAY: i64 = 86_400_000;
const WEEK: i64 = 7 * DAY;
const KAHL_EPOCH: i64 = 1_391_990_400_000; // 2014-02-10 00:00 UTC, a Monday.

#[derive(Debug, Serialize)]
struct Evidence {
    end: i64,
    count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Reset {
    id: String,
    occurrence_id: Option<String>,
    start: Option<i64>,
    end: i64,
}

#[derive(Serialize)]
pub(crate) struct ProjectedEvidence {
    rows: BTreeMap<&'static str, Evidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<String>,
}

pub(super) fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

pub(super) fn integer(value: &Value) -> Option<i64> {
    let value = [
        "$numberLong",
        "$numberInt",
        "$numberDouble",
        "$numberDecimal",
        "$numberFloat",
    ]
    .into_iter()
    .find_map(|key| value.get(key))
    .unwrap_or(value);
    value.as_i64().or_else(|| {
        let text = value.as_str()?;
        text.trim().parse().ok()
    })
}

fn active_reset<'a>(resets: &'a [Reset], id: &str, now: i64) -> Option<&'a Reset> {
    resets
        .iter()
        .find(|row| row.id == id && row.end > now && row.start.is_none_or(|start| start <= now))
}

fn project(
    inventory: &Value,
    modified: i64,
    resets: &[Reset],
    now: i64,
) -> BTreeMap<&'static str, Evidence> {
    let day = now.div_euclid(DAY) * DAY;
    let week_index = (now - KAHL_EPOCH).div_euclid(WEEK);
    let week = KAHL_EPOCH + week_index * WEEK;
    let mut evidence = BTreeMap::new();
    let mut insert = |id, end, count, detail| {
        evidence.insert(id, Evidence { end, count, detail });
    };

    for (id, field) in [
        ("sortie", "LastSortieReward"),
        ("archonHunt", "LastLiteSortieReward"),
    ] {
        let Some(reset) = active_reset(resets, id, now) else {
            continue;
        };
        let Some(occurrence_id) = reset
            .occurrence_id
            .as_deref()
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        if rows(&inventory[field])
            .any(|row| row["SortieId"]["$oid"].as_str() == Some(occurrence_id))
        {
            insert(id, reset.end, 1, None);
        }
    }

    if let Some(reset) =
        integer(&inventory["EntratiVaultCountResetDate"]["$date"]).filter(|&end| end > now)
    {
        if reset == week + WEEK {
            if let Some(count) =
                integer(&inventory["EntratiVaultCountLastPeriod"]).filter(|&n| n >= 0)
            {
                insert("netracells", reset, count.min(5) as u64, None);
            }
        }
        for (id, field) in [
            ("archimedeaLab", "EntratiLabConquestCacheScoreMission"),
            ("archimedeaHex", "EchoesHexConquestCacheScoreMission"),
        ] {
            if let (Some(active), Some(score)) = (
                active_reset(resets, id, now),
                integer(&inventory[field]).filter(|&n| n > 0),
            ) {
                if active.end <= reset {
                    insert(id, active.end, 0, Some(format!("Score relevé : {score}")));
                }
            }
        }
    }

    if (day..=now).contains(&modified) {
        for (id, field) in [("standing", "DailyAffiliation"), ("focus", "DailyFocus")] {
            if let Some(points) = integer(&inventory[field]).filter(|&n| n >= 0) {
                let detail = (points > 0).then(|| format!("{points} points restants"));
                insert(id, day + DAY, u64::from(points == 0), detail);
            }
        }
        let task = &inventory["LibraryActiveDailyTaskInfo"];
        if let (Some(scans), Some(required)) =
            (integer(&task["Scans"]), integer(&task["ScansRequired"]))
        {
            if scans >= 0 && required > 0 {
                insert(
                    "simaris",
                    day + DAY,
                    0,
                    Some(format!("Analyses : {}/{required}", scans.min(required))),
                );
            }
        }
    }

    let recent_missions: Vec<_> = rows(&inventory["PeriodicMissionCompletions"])
        .filter_map(|row| Some((row["tag"].as_str()?, integer(&row["date"]["$date"])?)))
        .filter(|&(_, time)| (week..=now.min(modified)).contains(&time))
        .collect();
    for (id, prefix) in [("clem", "GetClem"), ("ayatan", "TreasureHunt")] {
        if recent_missions
            .iter()
            .any(|&(tag, _)| tag.starts_with(prefix))
        {
            insert(id, week + WEEK, 1, None);
        }
    }
    let incursions = recent_missions
        .iter()
        .filter(|&&(_, time)| time >= day)
        .filter_map(|&(tag, _)| {
            let index = tag.strip_prefix("HardDaily")?;
            if !index.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            index.parse::<u64>().ok()
        })
        .collect::<BTreeSet<_>>();
    if !incursions.is_empty() {
        insert(
            "incursions",
            day + DAY,
            incursions.len().min(5) as u64,
            None,
        );
    }

    if rows(&inventory["Affiliations"])
        .filter(|row| row["Tag"].as_str() == Some("KahlSyndicate"))
        .flat_map(|row| rows(&row["WeeklyMissions"]))
        .any(|row| {
            integer(&row["WeekCount"]) == Some(week_index) && row["CompletedMission"] == true
        })
    {
        insert("kahl", week + WEEK, 1, None);
    }
    evidence
}

#[tauri::command]
pub(crate) async fn world_tracker_evidence(
    app: tauri::AppHandle,
    resets: Vec<Reset>,
) -> Result<ProjectedEvidence, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let warning = refresh_inventory(&mut library).err();
        let inventory = &library.inventory;
        let rows = inventory
            .modified()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|modified| {
                project(
                    inventory.snapshot(),
                    modified.as_millis() as i64,
                    &resets,
                    now,
                )
            })
            .unwrap_or_default();
        Ok(ProjectedEvidence { rows, warning })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wfhelper_rust::world::parse_time;

    fn time(value: &str) -> i64 {
        parse_time(value).unwrap()
    }

    fn date(ms: i64) -> Value {
        json!({"$date": {"$numberLong": ms.to_string()}})
    }

    #[test]
    fn incursions_count_distinct_numeric_tags_in_the_observed_utc_day() {
        let day = time("2026-12-06T00:00:00Z");
        let now = day + DAY / 2;
        let check = |tags: &[(&str, i64)], modified, at| {
            let inventory = json!({"PeriodicMissionCompletions": tags.iter()
                .map(|(tag, timestamp)| json!({"tag": tag, "date": date(*timestamp)}))
                .collect::<Vec<_>>()});
            project(&inventory, modified, &[], at)
                .get("incursions")
                .map(|row| (row.count, row.end))
        };
        let mut tags = vec![
            ("HardDaily3", day),
            ("HardDaily7", day + 1),
            ("HardDaily7", day + 2),
            ("HardDaily007", day + 3),
            ("HardDaily12", day - 1),
            ("HardDaily13", now + 1),
            ("HardDaily14", now + 101),
            ("HardDaily+15", day),
            ("HardDaily", day),
            ("HardDaily17extra", day),
        ];
        assert_eq!(check(&tags, now - 1, now), Some((2, day + DAY)));
        assert_eq!(check(&tags, now + 100, now), Some((2, day + DAY)));
        assert_eq!(check(&tags, day - 1, now), None);
        assert_eq!(check(&tags, now, day + DAY), None);

        tags.extend([
            ("HardDaily21", day),
            ("HardDaily42", day),
            ("HardDaily128", day),
            ("HardDaily300", day),
        ]);
        assert_eq!(check(&tags, now, now), Some((5, day + DAY)));
    }

    #[test]
    fn dated_evidence_distinguishes_current_occurrences_and_ambiguous_completion() {
        let now = time("2026-12-06T12:00:00Z");
        let day = time("2026-12-06T00:00:00Z");
        let tomorrow = time("2026-12-07T00:00:00Z");
        let resets: Vec<Reset> = serde_json::from_value(json!([
            json!({"id":"sortie", "occurrenceId":"live-sortie", "start":day,"end":tomorrow}),
            json!({"id":"archonHunt", "occurrenceId":"other-hunt","start":day,"end":tomorrow}),
            json!({"id":"archimedeaLab","start":day,"end":tomorrow}),
        ]))
        .unwrap();
        let inventory = json!({
            "LastSortieReward": [{"SortieId":{"$oid":"live-sortie"}}],
            "LastLiteSortieReward": [{"SortieId":{"$oid":"old-hunt"}}],
            "EntratiVaultCountLastPeriod": 2,
            "EntratiVaultCountResetDate": date(tomorrow),
            "EntratiLabConquestCacheScoreMission": 21,
            "DailyAffiliation": {"$numberLong":"0"},
            "DailyFocus": 125000,
            "LibraryActiveDailyTaskInfo":{"Scans":3,"ScansRequired":3},
            "PeriodicMissionCompletions":[
                {"tag":"HardDaily1","date":date(day)},
                {"tag":"HardDaily1","date":date(day)},
                {"tag":"HardDaily2","date":date(day-1)},
                {"tag":"HardDaily3","date":date(tomorrow)},
                {"tag":"TreasureHuntD","date":date(day-1)}
            ]
        });
        let rows = project(&inventory, now, &resets, now);
        assert_eq!((rows["sortie"].count, rows["sortie"].end), (1, tomorrow));
        assert!(!rows.contains_key("archonHunt"));
        assert_eq!(rows["netracells"].count, 2);
        assert_eq!(rows["archimedeaLab"].count, 0);
        assert_eq!(
            rows["archimedeaLab"].detail.as_deref(),
            Some("Score relevé : 21")
        );
        assert_eq!(rows["standing"].count, 1);
        assert_eq!(rows["focus"].count, 0);
        assert_eq!(rows["simaris"].count, 0);
        assert_eq!(rows["incursions"].count, 1);
        assert_eq!(rows["ayatan"].count, 1);

        let stale = project(&inventory, day - 1, &resets, now);
        for id in ["standing", "focus", "simaris"] {
            assert!(
                !stale.contains_key(id),
                "{id} came from yesterday's snapshot"
            );
        }
        let expired = project(&inventory, now, &resets, tomorrow);
        for id in [
            "sortie",
            "archonHunt",
            "netracells",
            "archimedeaLab",
            "incursions",
        ] {
            assert!(
                !expired.contains_key(id),
                "{id} was counted across the reset"
            );
        }
    }
}
