//! Owned copies only. Adapted from Electron 06fa6897 (MIT), src/lib/inventory.ts
//! and inventory/rankExtraction.ts. No XP, price or assumed rank for missing data.
use crate::Inventory;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) type ById = BTreeMap<String, ModRanks>;

#[derive(Serialize)]
pub(super) struct ModRanks {
    ranks: Vec<RankCount>,
    unranked: String,
    unknown: String,
}

#[derive(Serialize)]
struct RankCount {
    rank: u8,
    quantity: String,
}

#[derive(Default)]
struct Counts {
    // Two separately validated u64 collections can exceed u64 when combined.
    total: u128,
    ranks: BTreeMap<u8, u128>,
    unranked: u128,
    unknown: u128,
}

impl Counts {
    fn finish(mut self) -> ModRanks {
        // A mirrored instance already consumed by a different collection, or a
        // future change to core counting, must never produce extra owned copies.
        if self.ranks.values().sum::<u128>() + self.unranked + self.unknown != self.total {
            self.ranks.clear();
            self.unranked = 0;
            self.unknown = self.total;
        }
        ModRanks {
            ranks: self
                .ranks
                .into_iter()
                .map(|(rank, count)| RankCount {
                    rank,
                    quantity: count.to_string(),
                })
                .collect(),
            unranked: self.unranked.to_string(),
            unknown: self.unknown.to_string(),
        }
    }
}

// WFCD 1.1276.6 mod families also include augments, stances and precepts.
// Upgrades contains other objects (arcanes, Focus, etc.) as well.
fn is_mod(id: &str) -> bool {
    let path = id.to_ascii_lowercase();
    if !path.starts_with("/lotus/")
        || [
            "/arcane/",
            "/arcanes/",
            "/cosmeticenhancer/",
            "/cosmeticenhancers/",
            "/fusionbundles/",
            "/upgrades/focus/",
        ]
        .iter()
        .any(|part| path.contains(part))
    {
        return false;
    }
    path.contains("/mods/")
        || (path.starts_with("/lotus/powersuits/")
            && (path.ends_with("card") || path.ends_with("mod")))
        || path.contains("/sentinelprecepts/")
        || (path.contains("/pets/")
            && (path.contains("precept") || path.contains("/beastweapons/stances/")))
        || path.contains("/meleetrees/")
        || path.ends_with("augment")
        || path.starts_with("/lotus/upgrades/empoweredheavymelee/")
        || path.starts_with("/lotus/upgrades/grimoire/")
        || path.starts_with("/lotus/upgrades/tau/")
}

pub(super) fn project(inventory: &Inventory) -> Option<ById> {
    let snapshot = inventory.snapshot();
    snapshot.as_object()?;
    let mut mods = HashMap::<&str, Counts>::new();
    for (category, id, quantity) in &inventory.rows {
        if matches!(category.as_str(), "Upgrades" | "RawUpgrades") && is_mod(id) {
            mods.entry(id).or_default().total += u128::from(*quantity);
        }
    }
    // Match wfhelper_rust::project_inventory: Upgrades are individual copies,
    // RawUpgrades are stacks, and an ItemId mirror is counted just once.
    let mut seen = HashSet::new();
    for category in ["Upgrades", "RawUpgrades"] {
        let raw = category == "RawUpgrades";
        for entry in snapshot[category].as_array().into_iter().flatten() {
            let Some(id) = entry["ItemType"].as_str() else {
                continue;
            };
            let Some(counts) = mods.get_mut(id) else {
                continue;
            };
            let instance = entry["ItemId"]["$oid"]
                .as_str()
                .or_else(|| entry["ItemId"].as_str())
                .filter(|s| !s.is_empty());
            if instance.is_some_and(|key| !seen.insert((id, key))) {
                continue;
            }
            let count = if raw {
                entry["ItemCount"].as_u64().unwrap_or(1)
            } else {
                1
            };
            if count == 0 {
                continue;
            }
            let bucket = match read_rank(entry) {
                Rank::Known(rank) => counts.ranks.entry(rank).or_default(),
                Rank::Missing if raw => &mut counts.unranked,
                _ => &mut counts.unknown,
            };
            *bucket += u128::from(count);
        }
    }
    Some(
        mods.into_iter()
            .map(|(id, counts)| (id.to_owned(), counts.finish()))
            .collect(),
    )
}

enum Rank {
    Known(u8),
    Missing,
    Invalid,
}

fn number(value: &Value) -> Option<u8> {
    let value = [
        "$numberInt",
        "$numberLong",
        "$numberDouble",
        "$numberDecimal",
        "$numberFloat",
    ]
    .iter()
    .find_map(|key| value.get(key))
    .unwrap_or(value);
    let n = value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse::<f64>().ok())?;
    (n.fract() == 0.0 && (0.0..=10.0).contains(&n)).then_some(n as u8)
}

const RANK_KEYS: &[&str] = &[
    "Rank",
    "ItemLevel",
    "Level",
    "ModRank",
    "FusionLevel",
    "UpgradeLevel",
    "CurrentLevel",
    "CurrentRank",
    "ItemRank",
    "UpgradeRank",
    "lvl",
    "rnk",
    "lv",
    "UpgradeLvl",
    "CurrentLvl",
    "ItemLvl",
];
const MAX_KEYS: &[&str] = &[
    "MaxRank",
    "ItemMaxRank",
    "UpgradeMax",
    "UpgradeMaxRank",
    "MaxUpgradeLevel",
    "MaxLevel",
    "MaxLvl",
    "MaxLv",
    "MaxUpgradeRank",
    "MaxUpgradeLvl",
    "MaxModRank",
];

fn rank_field<'a>(data: &'a Value, depth: u8, keys: &[&str]) -> Option<&'a Value> {
    if let Some(fields) = data.as_object() {
        // Prefer the explicit fields in Electron order before looking for aliases.
        if let Some(value) = keys.iter().find_map(|&key| fields.get(key)) {
            return Some(value);
        }
        for (key, value) in fields {
            let normalized = key.replace(['_', '-'], "");
            if keys
                .iter()
                .any(|name| normalized.eq_ignore_ascii_case(name))
            {
                return Some(value);
            }
        }
        if depth > 0 {
            return fields
                .iter()
                .filter(|(key, _)| {
                    !key.eq_ignore_ascii_case("UpgradeFingerprint")
                        && !key.eq_ignore_ascii_case("challenge")
                })
                .find_map(|(_, value)| rank_field(value, depth - 1, keys));
        }
    } else if depth > 0 {
        return data
            .as_array()?
            .iter()
            .find_map(|value| rank_field(value, depth - 1, keys));
    }
    None
}

fn read_rank(entry: &Value) -> Rank {
    let checked = |value: &Value| {
        let max = rank_field(entry, 3, MAX_KEYS)
            .and_then(number)
            .unwrap_or(10);
        number(value)
            .filter(|rank| *rank <= max)
            .map_or(Rank::Invalid, Rank::Known)
    };
    let explicit = rank_field(entry, 3, RANK_KEYS);
    if let Some(value) = explicit {
        if !value.is_null() && !value.as_str().is_some_and(|s| s.trim().is_empty()) {
            return checked(value);
        }
    }
    let Some(mut fp) = entry
        .get("UpgradeFingerprint")
        .or_else(|| entry.get("upgradeFingerprint"))
    else {
        return if explicit.is_some() {
            Rank::Invalid
        } else {
            Rank::Missing
        };
    };
    let mut decoded;
    for _ in 0..3 {
        let Some(text) = fp.as_str() else { break };
        let Ok(payload) = serde_json::from_str::<Value>(text) else {
            return Rank::Invalid;
        };
        decoded = payload;
        fp = &decoded;
    }
    rank_field(fp, 2, RANK_KEYS).map_or(Rank::Invalid, checked)
}

#[cfg(test)]
mod tests {
    use crate::{project_inventory_snapshot, Inventory};
    use serde_json::{json, Value};

    fn snapshot(input: Value) -> Value {
        let file = tempfile::NamedTempFile::new().unwrap();
        serde_json::to_writer(&file, &json!({"InventoryJson":input})).unwrap();
        let inventory = Inventory::load(file.path(), None).unwrap().unwrap();
        serde_json::to_value(project_inventory_snapshot(
            &inventory,
            inventory.revision(),
            None,
        ))
        .unwrap()
    }

    #[test]
    fn combines_stacks_and_distinct_copies_by_exact_id_without_counting_mirrors() {
        let a = "/Lotus/Upgrades/Mods/A/TestMod";
        let b = "/Lotus/Upgrades/Mods/B/TestMod";
        let result = snapshot(json!({
            "Upgrades":[
                {"ItemType":a,"ItemId":{"$oid":"one"},"ItemCount":9,"Rank":5},
                {"ItemType":a,"ItemId":"one","Rank":5},
                {"ItemType":a,"ItemId":"two","UpgradeFingerprint":"{\"lvl\":5}"},
                {"ItemType":a,"Rank":0,"UpgradeFingerprint":{"lvl":3}},
                {"ItemType":a,"XP":900},
                {"ItemType":b,"ItemId":"one","ModRank":1}
            ],
            "RawUpgrades":[
                {"ItemType":a,"ItemId":"two","ItemCount":3},
                {"ItemType":a,"ItemCount":4},
                {"ItemType":a,"ItemCount":2,"Rank":0},
                {"ItemType":a,"ItemCount":0,"Rank":7}
            ]
        }));
        assert_eq!(
            result["mod_ranks"],
            json!({
                (a):{"ranks":[{"rank":0,"quantity":"3"},{"rank":5,"quantity":"2"}],
                     "unranked":"4","unknown":"1"},
                (b):{"ranks":[{"rank":1,"quantity":"1"}],"unranked":"0","unknown":"0"}
            })
        );
        assert_eq!(result["rows"].as_array().unwrap().len(), 3);
        assert_eq!(result["rows"][0]["quantity"], "6");
        assert_eq!(result["rows"][1]["quantity"], "4");
    }

    #[test]
    fn reads_boxed_levels_and_encoded_fingerprints_without_guessing_corrupt_ranks() {
        let id = "/Lotus/Powersuits/Infestation/InfestPassiveAugmentCard";
        let result = snapshot(json!({
            "Upgrades":[
                {"ItemType":id,"UpgradeData":{"CurrentRank":{"$numberInt":"2"}}},
                {"ItemType":id,"upgradeFingerprint":json!("{\"lvl\":\"3\"}").to_string()},
                {"ItemType":id,"UpgradeFingerprint":"{"},
                {"ItemType":id,"UpgradeFingerprint":{"lvlReq":8,"challenge":{"Progress":4}}},
                {"ItemType":id,"MaxRank":10},
                {"ItemType":id,"Rank":-1},
                {"ItemType":id,"Rank":2.5}
            ],
            "RawUpgrades":[
                {"ItemType":id,"ItemCount":9007199254740993_u64},
                {"ItemType":id,"ItemCount":2,"Rank":"?"}
            ]
        }));
        assert_eq!(
            result["mod_ranks"][id],
            json!({
                "ranks":[{"rank":2,"quantity":"1"},{"rank":3,"quantity":"1"}],
                "unranked":"9007199254740993","unknown":"7"
            })
        );
    }

    #[test]
    fn projects_augments_without_art_and_rejects_ranks_above_the_reported_cap() {
        let id = "/Lotus/Powersuits/Devourer/DevourerPassiveAugmentCard";
        let result = snapshot(json!({
            "Upgrades":[
                {"ItemType":id,"Rank":null,"UpgradeFingerprint":{"lvl":2}},
                {"ItemType":id,"Rank":5,"MaxRank":3},
                {"ItemType":id,"UpgradeData":{"CurrentRank":4,"MaxRank":3}},
                {"ItemType":id,"Rank":" ","UpgradeFingerprint":{"lvl":0}}
            ]
        }));
        assert_eq!(
            result["mod_ranks"][id],
            json!({
                "ranks":[{"rank":0,"quantity":"1"},{"rank":2,"quantity":"1"}],
                "unranked":"0","unknown":"2"
            })
        );
    }

    #[test]
    fn separates_unavailable_inventory_from_a_loaded_inventory_without_mods() {
        let absent = project_inventory_snapshot(&Inventory::default(), None, None);
        assert_eq!(
            serde_json::to_value(absent).unwrap().get("mod_ranks"),
            Some(&Value::Null)
        );
        let data = snapshot(json!({
            "Upgrades":[{"ItemType":"/Lotus/Upgrades/CosmeticEnhancers/A","Rank":4}],
            "RawUpgrades":[
                {"ItemType":"/Lotus/Types/Items/MiscItems/ControlModule","ItemCount":42},
                {"ItemType":"/Lotus/Upgrades/Focus/Test"},
                {"ItemType":"/Lotus/Upgrades/FusionBundles/Test"}
            ],
            "Suits":[{"ItemType":"/Lotus/Powersuits/Test","Rank":1}]
        }));
        assert_eq!(data["mod_ranks"], json!({}));
    }
}
