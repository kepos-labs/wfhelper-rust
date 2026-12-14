//! Owned copies only. Adapted from Electron 06fa6897 (MIT), src/lib/inventory.ts
//! and inventory/rankExtraction.ts. No XP, price or assumed rank for missing data.
use crate::Inventory;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use wfhelper_rust::{inventory_stack_quantity, is_inventory_arcane, is_inventory_mod};

pub(super) type ByCategory = BTreeMap<&'static str, BTreeMap<String, ModRanks>>;

#[derive(Serialize)]
pub(super) struct ModRanks {
    #[serde(skip_serializing_if = "Option::is_none")]
    max_rank: Option<u8>,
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
            max_rank: None,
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

pub(super) fn project(inventory: &Inventory) -> Option<ByCategory> {
    let snapshot = inventory.snapshot();
    snapshot.as_object()?;
    let mut result = ByCategory::new();
    // Keep the core collection order: the first occurrence of an ItemId wins.
    let mut seen = HashSet::new();
    let mut caps = HashMap::<&str, Option<u8>>::new();
    for category in ["Upgrades", "RawUpgrades", "Arcanes"] {
        let raw = category == "RawUpgrades";
        let mut mods = HashMap::<&str, Counts>::new();
        for (source, id, quantity) in &inventory.rows {
            if source == category && (category == "Arcanes" || is_inventory_mod(id) || is_inventory_arcane(id)) {
                mods.entry(id).or_default().total += u128::from(*quantity);
            }
        }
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
            // Core ignores malformed entries in the optional Arcanes array.
            let Some(count) = inventory_stack_quantity(entry) else { continue };
            if count == 0 {
                continue;
            }
            let cap = rank_field(entry, 3, MAX_KEYS).and_then(number).filter(|n| *n > 0);
            if let Some(max) = cap {
                caps.entry(id).and_modify(|known| {
                    if *known != Some(max) {
                        *known = None;
                    }
                }).or_insert(Some(max));
            }
            let bucket = match read_rank(entry, cap) {
                Rank::Known(rank) => counts.ranks.entry(rank).or_default(),
                Rank::Missing if raw => &mut counts.unranked,
                _ => &mut counts.unknown,
            };
            *bucket += u128::from(count);
        }
        if !mods.is_empty() {
            result.insert(category, mods.into_iter()
                .map(|(id, counts)| (id.to_owned(), counts.finish()))
                .collect());
        }
    }
    for collection in result.values_mut() {
        for (id, counts) in collection {
            counts.max_rank = caps.get(id.as_str()).copied().flatten();
        }
    }
    Some(result)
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
    "ArcaneRank",
    "ArcaneLvl",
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
    "MaxArcaneRank",
    "MaxArcaneLevel",
    "MaxArcaneLvl",
    "MaxArcaneLv",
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

fn read_rank(entry: &Value, cap: Option<u8>) -> Rank {
    let checked = |value: &Value| {
        number(value)
            .filter(|rank| *rank <= cap.unwrap_or(10))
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
            &Default::default(),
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
                "Upgrades":{
                    (a):{"ranks":[{"rank":0,"quantity":"1"},{"rank":5,"quantity":"10"}],
                         "unranked":"0","unknown":"1"},
                    (b):{"ranks":[{"rank":1,"quantity":"1"}],"unranked":"0","unknown":"0"}
                },
                "RawUpgrades":{
                    (a):{"ranks":[{"rank":0,"quantity":"2"}],"unranked":"4","unknown":"0"}
                }
            })
        );
        assert_eq!(result["rows"].as_array().unwrap().len(), 3);
        assert_eq!(result["rows"][0]["quantity"], "6");
        assert_eq!(result["rows"][1]["quantity"], "12");
    }

    #[test]
    fn ranked_upgrade_piles_keep_their_explicit_counts_including_zero() {
        let id = "/Lotus/Upgrades/Mods/Shotgun/DualStat/AcceleratedBlastMod";
        let result = snapshot(json!({
            "Upgrades":[
                {"ItemType":id,"ItemCount":1,"UpgradeData":{"CurrentRank":0,"MaxRank":3}},
                {"ItemType":id,"ItemCount":2,"UpgradeData":{"CurrentRank":3,"MaxRank":3}},
                {"ItemType":id,"ItemCount":0,"Rank":1},
                {"ItemType":id,"ItemCount":5,"ItemId":"stack"}
            ],
            "RawUpgrades":[{"ItemType":id,"ItemCount":5,"ItemId":{"$oid":"stack"}}]
        }));
        assert_eq!(result["rows"].as_array().unwrap().len(), 1);
        assert_eq!(result["rows"][0]["quantity"], "8");
        assert_eq!(
            result["mod_ranks"]["Upgrades"][id],
            json!({
                "ranks":[{"rank":0,"quantity":"1"},{"rank":3,"quantity":"2"}],
                "unranked":"0","unknown":"5","max_rank":3
            })
        );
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
            result["mod_ranks"]["Upgrades"][id],
            json!({
                "ranks":[{"rank":2,"quantity":"1"},{"rank":3,"quantity":"1"}],
                "unranked":"0","unknown":"5","max_rank":10
            })
        );
        assert_eq!(result["mod_ranks"]["RawUpgrades"][id],
            json!({"ranks":[],"unranked":"9007199254740993","unknown":"2","max_rank":10}));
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
            result["mod_ranks"]["Upgrades"][id],
            json!({
                "ranks":[{"rank":0,"quantity":"1"},{"rank":2,"quantity":"1"}],
                "unranked":"0","unknown":"2","max_rank":3
            })
        );
    }

    #[test]
    fn arcane_piles_preserve_physical_copies_and_skip_mirrors() {
        let id = "/Lotus/Upgrades/CosmeticEnhancers/Defensive/GolemArcaneShieldRegenOnDamage";
        let result = snapshot(json!({
            "Upgrades":[
                {"ItemType":id,"ItemId":"a","ItemCount":8,"ArcaneInfo":{"ArcaneRank":4,"MaxArcaneRank":5}},
                {"ItemType":id,"ItemCount":2,"UpgradeFingerprint":{"lvl":5}}
            ],
            "RawUpgrades":[
                {"ItemType":id,"ItemId":{"$oid":"a"},"ItemCount":8},
                {"ItemType":id,"ItemCount":3}
            ],
            "Arcanes":[
                {"ItemType":id,"ItemCount":0,"Rank":3},
                {"ItemType":id,"ItemCount":"invalid"},
                {"ItemType":id,"ItemCount":2,"ArcaneLvl":1},
                {"ItemType":id,"ItemCount":1,"ArcaneRank":7}
            ]
        }));
        let ranks = &result["mod_ranks"];
        assert_eq!(ranks["Upgrades"][id], json!({
            "ranks":[{"rank":4,"quantity":"8"},{"rank":5,"quantity":"2"}],
            "max_rank":5,"unranked":"0","unknown":"0"
        }));
        assert_eq!(ranks["RawUpgrades"][id]["unranked"], "3");
        assert_eq!(ranks["Arcanes"][id]["ranks"][0], json!({"rank":1,"quantity":"2"}));
        assert_eq!(ranks["Arcanes"][id]["max_rank"], 5);
        assert_eq!(result["rows"].as_array().unwrap().iter().map(|row|
            row["quantity"].as_str().unwrap().parse::<u64>().unwrap()).sum::<u64>(), 16);
    }

    #[test]
    fn separates_unavailable_inventory_from_a_loaded_inventory_without_ranked_items() {
        let absent = project_inventory_snapshot(&Inventory::default(), None, None, &Default::default());
        assert_eq!(
            serde_json::to_value(absent).unwrap().get("mod_ranks"),
            Some(&Value::Null)
        );
        let data = snapshot(json!({
            "Upgrades":[{"ItemType":"/Lotus/Upgrades/Focus/B","Rank":4}],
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
