use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

// Derived from the WFCD mirror of the PC reward tables on warframe.com/droptables.
static TABLES: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("bounty-stages.json")).expect("bundled bounty tables")
});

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
    pool.iter().filter_map(|reward| {
        let id = crate::wiki_view::exact_item_id(reward)?;
        let item = crate::item_catalog::presentation(id);
        Some((name(reward), json!({"id":id,"image":item.image,"fallbackImage":item.fallback_image})))
    }).collect()
}

pub(super) fn verified_stages(job: &Value, pool: &[&str]) -> Option<Value> {
    let key = table_key(job)?;
    let table = TABLES.get(&key)?.as_array()?;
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
    let mut groups = Vec::<(&str, Vec<Value>)>::new();
    let mut grouped = BTreeMap::new();
    for row in table {
        let stage = row[0].as_str().unwrap_or("Table générale");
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
    Some(json!({
        "rotation": key.rsplit_once(':')?.1,
        "groups": groups.into_iter().map(|(stage, rows)| json!({"stage": stage, "rows": rows})).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reward_cards_resolve_quantities_without_guessing_an_ambiguous_mod() {
        let catalogue = reward_catalogue(&["2X Morphics", "Pressure Point", "1,500 Credits Cache"]);
        assert_eq!(catalogue["2x morphics"]["id"], "/Lotus/Types/Items/MiscItems/Morphic");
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
