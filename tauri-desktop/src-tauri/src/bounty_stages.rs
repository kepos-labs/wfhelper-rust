use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::Duration;

// Derived from the WFCD mirror of the PC reward tables on warframe.com/droptables.
static TABLES: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("bounty-stages.json")).expect("bundled bounty tables")
});

static OBJECTIVES: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("bounty-objectives.json")).expect("bundled bounty objectives")
});

fn tables() -> &'static Value {
    crate::equipment_catalog::active().and_then(|graph| graph.bounties.get("stages")).unwrap_or(&TABLES)
}

const ORACLE: &str = "https://oracle.browse.wf/bounty-cycle";
const BOUNTY_PERIOD: i64 = 9_000_000;

#[derive(Default)]
struct OracleCache {
    retry_at: i64,
    pending: bool,
    value: Option<Value>,
}

static ORACLE_CACHE: LazyLock<Mutex<OracleCache>> = LazyLock::new(Mutex::default);
static ORACLE_READY: Condvar = Condvar::new();

pub(super) fn refresh_oracle(now: i64) {
    let Ok(mut cache) = ORACLE_CACHE.lock() else {
        return;
    };
    if cache.pending || now < cache.retry_at {
        return;
    }
    cache.pending = true;
    cache.retry_at = now.saturating_add(60_000);
    tauri::async_runtime::spawn_blocking(move || {
        let value = crate::fetch_json(ORACLE).ok();
        if let Ok(mut cache) = ORACLE_CACHE.lock() {
            if let Some((value, end)) =
                value.and_then(|value| oracle_end(&value, now).map(|end| (value, end)))
            {
                cache.retry_at = end;
                cache.value = Some(value);
            }
            cache.pending = false;
            ORACLE_READY.notify_all();
        }
    });
}

pub(super) fn cached_oracle(now: i64) -> Option<Value> {
    // Let the seed request race the unrelated World fetch, with a bounded wait
    // for the first useful snapshot when the normalized feed is already cached.
    let (cache, _) = ORACLE_READY
        .wait_timeout_while(ORACLE_CACHE.lock().ok()?, Duration::from_secs(1), |cache| {
            cache.pending
        })
        .ok()?;
    cache
        .value
        .as_ref()
        .filter(|value| oracle_end(value, now).is_some())
        .cloned()
}

fn oracle_end(value: &Value, now: i64) -> Option<i64> {
    value["expiry"]
        .as_i64()
        .filter(|&end| (1..=BOUNTY_PERIOD).contains(&end.saturating_sub(now)))
}

fn oracle_objective(tag: &str, row: &Value) -> Option<String> {
    let family = match tag {
        "ZarimanSyndicate" => "Zariman/",
        "EntratiLabSyndicate" => "EntratiLab/",
        "HexSyndicate" => "Vania/",
        _ => return None,
    };
    let challenge = row["challenge"].as_str()?;
    if !challenge
        .strip_prefix("/Lotus/Types/Challenges/")?
        .starts_with(family)
    {
        return None;
    }
    let objective = crate::equipment_catalog::active()
        .and_then(|graph| graph.bounties["objectives"][challenge].as_str())
        .or_else(|| OBJECTIVES.get(challenge).map(String::as_str))?;
    if !objective.contains("|ALLY|") {
        return Some(objective.to_owned());
    }
    let ally = row["ally"]
        .as_str()
        .and_then(|path| path.strip_prefix("/Lotus/Types/Gameplay/1999Wf/ProtoframeAllies/"))
        .and_then(|name| name.strip_suffix("AllyAgent"))
        .filter(|name| {
            matches!(
                *name,
                "Amir" | "Aoi" | "Arthur" | "Eleanor" | "Lettie" | "Quincy"
            )
        });
    if let Some(ally) = ally {
        return Some(objective.replace("|ALLY|", ally));
    }
    // The exported title is optional; the remaining objective can still be
    // shown when its text needs no ally substitution.
    let (_, body) = objective.split_once(" · ")?;
    (!body.contains("|ALLY|")).then(|| body.to_owned())
}

pub(super) fn oracle_groups(value: &Value, existing: &[Value], now: i64) -> Vec<Value> {
    let Some(end) = oracle_end(value, now) else {
        return Vec::new();
    };
    // Oracle emits tier-ordered missions. These are WFHelper 2.1.1's exact in-game levels.
    const ZARIMAN: &[(u32, u32)] = &[(50, 55), (60, 65), (70, 75), (90, 95), (110, 115)];
    const CAVIA: &[(u32, u32)] = &[(55, 60), (65, 70), (75, 80), (95, 100), (115, 120)];
    const HEX: &[(u32, u32)] = &[
        (65, 70),
        (75, 80),
        (85, 90),
        (95, 100),
        (105, 110),
        (115, 120),
        (125, 130),
    ];
    [
        (
            "ZarimanSyndicate",
            "The Holdfasts",
            "zarimanRewards",
            ZARIMAN,
        ),
        ("EntratiLabSyndicate", "Cavia", "entratiLabRewards", CAVIA),
        ("HexSyndicate", "The Hex", "hexRewards", HEX),
    ]
    .into_iter()
    .filter_map(|(tag, name, family, levels)| {
        if existing
            .iter()
            .any(|row| row["id"] == tag || row["name"] == name)
        {
            return None;
        }
        let rows = value["bounties"][tag].as_array()?;
        if rows.len() != levels.len() {
            return None;
        }
        let jobs = rows
            .iter()
            .zip(levels)
            .filter_map(|(row, &(min, max))| {
                let node = row["node"].as_str()?;
                let entry = &tables()["oracleNodes"][node];
                if entry[0] != tag {
                    return None;
                }
                let name = entry[1].as_str()?;
                // These single-stage missions do not rotate with the open-world
                // rot field. 'C' is the mirror slot for their sole final table.
                if ["A", "B"]
                    .into_iter()
                    .any(|rot| tables().get(format!("{family}:{min}:{max}:{rot}")).is_some())
                {
                    return None;
                }
                let table = tables()[format!("{family}:{min}:{max}:C")].as_array()?;
                if table.is_empty()
                    || table.iter().any(|row| {
                        !row[0]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case("Final stage"))
                    })
                {
                    return None;
                }
                let rewards = table
                    .iter()
                    .map(|row| row[1].as_str())
                    .collect::<Option<Vec<_>>>()?;
                Some(json!({
                    "id":format!("{tag}:{min}:{max}"), "name":name, "levels":[min,max], "end":end,
                    "rewards":rewards, "rewardCatalogue":reward_catalogue(&rewards),
                    "detail": oracle_objective(tag, row),
                    "stages": stage_details(table, None),
                }))
            })
            .collect::<Vec<_>>();
        (jobs.len() == levels.len()).then(|| json!({"id":tag,"name":name,"end":end,"jobs":jobs}))
    })
    .collect()
}

fn table_key(job: &Value) -> Option<String> {
    let path = job["uniqueName"]
        .as_str()?
        .strip_prefix("/Lotus/Types/Game/MissionDecks/")?;
    let (directory, table) = path.split_once('/')?;
    let (family, prefix) = match directory {
        "EidolonJobMissionRewards" => ("cetusBountyRewards", "Tier"),
        "VenusJobMissionRewards" => ("solarisBountyRewards", "VenusTier"),
        "DeimosMissionRewards" if table.starts_with("VaultBountyTier") => {
            ("vault", "VaultBountyTier")
        }
        "DeimosMissionRewards" => ("deimosRewards", "Tier"),
        _ => return None,
    };
    let (tier, rotation) = table
        .strip_prefix(prefix)?
        .strip_suffix("Rewards")?
        .split_once("Table")?;
    if !matches!(tier, "A" | "B" | "C" | "D" | "E") || !matches!(rotation, "A" | "B" | "C") {
        return None;
    }
    let [min, max] = job["enemyLevels"].as_array()?.as_slice() else {
        return None;
    };
    Some(format!(
        "{family}:{}:{}:{rotation}",
        min.as_u64()?,
        max.as_u64()?
    ))
}

fn name(item: &str) -> String {
    item.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(super) fn reward_catalogue(pool: &[&str]) -> BTreeMap<String, Value> {
    pool.iter()
        .filter_map(|reward| {
            let id = crate::wiki_view::exact_item_id(reward)?;
            let item = crate::item_catalog::presentation(id);
            Some((
                name(reward),
                json!({"id":id,"image":item.image,"fallbackImage":item.fallback_image}),
            ))
        })
        .collect()
}

pub(super) fn verified_stages(job: &Value, pool: &[&str]) -> Option<Value> {
    let key = table_key(job)?;
    let table = tables().get(&key)?.as_array()?;
    // The mirror and live view update independently. A correct-looking reward
    // table name is insufficient when the rewards have changed.
    let live: BTreeSet<_> = pool.iter().map(|item| name(item)).collect();
    let reference = table
        .iter()
        .map(|row| row[1].as_str().map(name))
        .collect::<Option<BTreeSet<_>>>()?;
    if live.is_empty() || live != reference {
        return None;
    }
    Some(stage_details(
        table,
        key.rsplit_once(':').map(|(_, rotation)| rotation),
    ))
}

fn stage_details(table: &[Value], rotation: Option<&str>) -> Value {
    let mut groups = Vec::<(&str, Vec<Value>)>::new();
    let mut grouped = BTreeMap::new();
    for row in table {
        let stage = match row[0].as_str() {
            Some(label) if label.eq_ignore_ascii_case("Final stage") => "Final Stage",
            Some(label) => label,
            None => "Table générale",
        };
        let index = *grouped.entry(stage).or_insert_with(|| {
            groups.push((stage, Vec::new()));
            groups.len() - 1
        });
        let chance = row[2]
            .as_f64()
            .filter(|chance| (0.0..=100.0).contains(chance));
        groups[index]
            .1
            .push(json!({"item": row[1], "chance": chance, "rarity": row[3].as_str()}));
    }
    json!({
        "rotation": rotation,
        "groups": groups.into_iter().map(|(stage, rows)| json!({"stage": stage, "rows": rows})).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oracle_objectives_keep_exact_challenge_variant_and_ally() {
        let now = 1_796_515_200_000_i64;
        let mut oracle = json!({
            "expiry": now + 60_000, "bounties": { "HexSyndicate": [
                {"node":"SolNode853"},
                {"node":"SolNode858"},
                {"node":"SolNode852","challenge":"/Lotus/Types/Challenges/Vania/VaniaDestroySpeakersNormal",
                    "ally":"/Lotus/Types/Gameplay/1999Wf/ProtoframeAllies/AmirAllyAgent"},
                {"node":"SolNode852","challenge":"/Lotus/Types/Challenges/Vania/VaniaDestroySpeakersHard",
                    "ally":"/Lotus/Types/Gameplay/1999Wf/ProtoframeAllies/QuincyAllyAgent"},
                {"node":"SolNode856","challenge":"/Lotus/Types/Challenges/Vania/VaniaDestroySpeakersInvented",
                    "ally":"/Lotus/Types/Gameplay/1999Wf/ProtoframeAllies/QuincyAllyAgent"},
                {"node":"SolNode851","challenge":"/Lotus/Types/Challenges/Zariman/ZarimanKillAsOperatorEasyChallenge"},
                {"node":"SolNode852","challenge":"/Lotus/Types/Challenges/Vania/Lich/LichVaniaDestroyProps"}
            ]}
        });
        let before = oracle_groups(&oracle, &[], now);
        let jobs = before[0]["jobs"].as_array().unwrap();
        let facts = |row: &Value| row["detail"].as_str().unwrap_or("").to_owned();
        assert!(facts(&jobs[2]).contains("Amir") && facts(&jobs[2]).contains("10 haut-parleurs"));
        assert!(facts(&jobs[3]).contains("Quincy") && facts(&jobs[3]).contains("15 haut-parleurs"));
        assert!(jobs[4]["detail"].is_null());
        assert!(jobs[5]["detail"].is_null());
        assert!(facts(&jobs[6]).contains("75 objets stationnaires"));
        assert!(!facts(&jobs[6]).contains("Allié"));

        oracle["expiry"] = json!(now + 120_000);
        oracle["bounties"]["HexSyndicate"][2]["challenge"] =
            json!("/Lotus/Types/Challenges/Vania/VaniaSafeCracker");
        oracle["bounties"]["HexSyndicate"][2]["ally"] = Value::Null;
        let rotated = oracle_groups(&oracle, &[], now + 60_000);
        let refreshed = &rotated[0]["jobs"][2];
        assert!(facts(refreshed).contains("cache Techrot"));
        assert!(!facts(refreshed).contains("Amir"));
        assert_eq!(refreshed["stages"], jobs[2]["stages"]);
    }

    #[test]
    fn oracle_tiers_publish_only_exact_current_final_rewards() {
        let now = 1_796_515_200_000_i64;
        let mut oracle = json!({
            "expiry": now + 60_000, "rot": "A", "bounties": {
                "ZarimanSyndicate": ["SolNode232","SolNode230","SolNode235","SolNode231","SolNode233"],
                "EntratiLabSyndicate": ["SolNode721","SolNode719","SolNode717","SolNode715","SolNode718"],
                "HexSyndicate": ["SolNode853","SolNode858","SolNode852","SolNode850","SolNode856","SolNode851","SolNode852"],
            }
        });
        for rows in oracle["bounties"].as_object_mut().unwrap().values_mut() {
            for row in rows.as_array_mut().unwrap() {
                *row = json!({"node": row.as_str()});
            }
        }
        let existing = [];
        let groups = oracle_groups(&oracle, &existing, now);
        for (tag, count, levels, item, chance) in [
            ("ZarimanSyndicate", 5, [50, 55], "Voidplume Down", 13.04),
            ("EntratiLabSyndicate", 5, [55, 60], "Shrill Voca", 13.04),
            ("HexSyndicate", 7, [65, 70], "20X Efervon Sample", 14.63),
        ] {
            let group = groups.iter().find(|row| row["id"] == tag).unwrap();
            assert_eq!(group["jobs"].as_array().unwrap().len(), count);
            let first = &group["jobs"][0];
            assert_eq!(first["levels"], json!(levels));
            let stages = &first["stages"];
            assert!(stages["rotation"].is_null());
            assert_eq!(stages["groups"][0]["stage"], "Final Stage");
            let rows = stages["groups"][0]["rows"].as_array().unwrap();
            assert!(rows
                .iter()
                .any(|row| row["item"] == item && row["chance"] == chance));
        }
        assert!(oracle_groups(&oracle, &existing, now + 60_000).is_empty());
        assert!(oracle_groups(&oracle, &existing, now - 9_000_000).is_empty());
        let primary = [json!({"id":"HexSyndicate"})];
        assert!(oracle_groups(&oracle, &primary, now)
            .iter()
            .all(|row| row["id"] != "HexSyndicate"));
        oracle["bounties"]["HexSyndicate"][0]["node"] = json!("SolNode232");
        oracle["bounties"]["ZarimanSyndicate"]
            .as_array_mut()
            .unwrap()
            .pop();
        let guarded = oracle_groups(&oracle, &existing, now);
        assert_eq!(guarded.len(), 1);
        assert_eq!(guarded[0]["id"], "EntratiLabSyndicate");
    }

    #[test]
    fn reward_cards_resolve_quantities_without_guessing_an_ambiguous_mod() {
        let catalogue = reward_catalogue(&["2X Morphics", "Pressure Point", "1,500 Credits Cache"]);
        assert_eq!(
            catalogue["2x morphics"]["id"],
            "/Lotus/Types/Items/MiscItems/Morphic"
        );
        assert!(catalogue["2x morphics"]["image"].is_string());
        assert!(catalogue.get("pressure point").is_none());
        assert!(catalogue.get("1,500 credits cache").is_none());
    }
    #[test]
    fn exact_deck_and_level_match_preserves_distinct_stage_chances() {
        let mut job = json!({
            "uniqueName": "/Lotus/Types/Game/MissionDecks/EidolonJobMissionRewards/TierATableBRewards",
            "enemyLevels": [5, 15],
        });
        let pool = [
            "Pressure Point",
            "100X Cryotic",
            "1,500 Credits Cache",
            "50 Endo",
            "15X Grokdrul",
            "Gara Chassis Blueprint",
            "Hornet Strike",
            "Stretch",
            "2X Morphics",
        ];
        let result = verified_stages(&job, &pool).unwrap();
        assert_eq!(result["rotation"], "B");
        assert_eq!(result["groups"][0]["stage"], "Stage 1");
        assert_eq!(result["groups"][0]["rows"][0]["chance"], 20.0);
        assert_eq!(result["groups"][1]["rows"][0]["chance"], 15.49);
        let gara = |stage: usize| {
            result["groups"][stage]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["item"] == "Gara Chassis Blueprint")
                .unwrap()
        };
        assert_eq!(
            (gara(1)["chance"].as_f64(), gara(1)["rarity"].as_str()),
            (Some(7.52), Some("Rare"))
        );
        assert_eq!(
            (gara(3)["chance"].as_f64(), gara(3)["rarity"].as_str()),
            (Some(30.56), Some("Uncommon"))
        );
        assert!(verified_stages(&job, &pool[..8]).is_none());
        job["enemyLevels"] = json!([10, 30]);
        assert!(verified_stages(&job, &pool).is_none());
        job["uniqueName"] =
            json!("/Lotus/Types/Game/MissionDecks/EidolonJobMissionRewards/NarmerTableBRewards");
        assert!(verified_stages(&job, &pool).is_none());
    }
}
