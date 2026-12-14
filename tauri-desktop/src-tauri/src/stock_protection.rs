use crate::mastery_view;
use serde::{Serialize, Serializer};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
};
use wfhelper_rust::mastery;

#[derive(Clone, Copy, Serialize)]
pub(crate) struct Facts {
    #[serde(serialize_with = "serialize_count")]
    equipment_reserved: u64,
    equipment_complete: bool,
    mastery_pending: bool,
    tradable: Option<bool>,
}

fn serialize_count<S: Serializer>(count: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(count)
}

impl Facts {
    pub(crate) fn bound() -> Self {
        Self {
            equipment_reserved: 0,
            equipment_complete: true,
            mastery_pending: false,
            tradable: Some(false),
        }
    }
}

fn explicit_flag(entry: &Value, keys: &[&str]) -> Option<bool> {
    keys.iter().find_map(|key| {
        let value = &entry[*key];
        value
            .as_bool()
            .or_else(|| value.as_f64().map(|number| number != 0.0))
            .or_else(
                || match value.as_str()?.trim().to_ascii_lowercase().as_str() {
                    "true" | "yes" | "1" => Some(true),
                    "false" | "no" | "0" => Some(false),
                    _ => None,
                },
            )
    })
}

fn instance_id(raw: &Value) -> Option<&str> {
    raw["$oid"]
        .as_str()
        .or_else(|| raw.as_str())
        .filter(|id| !id.is_empty())
}

// Exact instance references in gear configs, including PvP, as in Electron's
// src/lib/inventory/entryNormalization.ts at 06fa6897 (MIT).
fn equipped_ids(snapshot: &Value) -> BTreeSet<&str> {
    let rows = snapshot
        .as_object()
        .into_iter()
        .flat_map(|data| data.values())
        .filter_map(Value::as_array)
        .flatten();
    rows.filter_map(|row| row["Configs"].as_array())
        .flatten()
        .flat_map(|config| {
            ["Upgrades", "PvpUpgrades"]
                .into_iter()
                .filter_map(|key| config[key].as_array())
        })
        .flatten()
        .filter_map(instance_id)
        .collect()
}

fn equipment_collection(category: &str) -> bool {
    matches!(
        category,
        "Suits"
            | "Sentinels"
            | "SpaceSuits"
            | "MechSuits"
            | "KubrowPets"
            | "MoaPets"
            | "Hoverboards"
            | "LongGuns"
            | "Pistols"
            | "Melee"
            | "SentinelWeapons"
            | "SpaceGuns"
            | "SpaceMelee"
            | "OperatorAmps"
    )
}

fn ranked(entry: &Value, category: &str) -> Option<bool> {
    let rank = [
        "Rank",
        "ItemLevel",
        "Level",
        "CurrentLevel",
        "CurrentRank",
        "ItemRank",
        "UpgradeRank",
    ]
    .into_iter()
    .filter_map(|key| entry[key].as_u64())
    .max()
    .map(|value| value > 0);
    let affinity = if matches!(
        category,
        "Suits"
            | "Sentinels"
            | "SpaceSuits"
            | "MechSuits"
            | "KubrowPets"
            | "MoaPets"
            | "Hoverboards"
    ) {
        1_000
    } else {
        500
    };
    match (rank, entry["XP"].as_u64().map(|xp| xp >= affinity)) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), _) | (_, Some(false)) => Some(false),
        _ => None,
    }
}

pub(crate) fn project(snapshot: &Value) -> BTreeMap<(&str, &str), Facts> {
    type Index = std::sync::OnceLock<BTreeSet<&'static str>>;
    static MASTERABLE: [Index;2] = [const {Index::new()};2];
    static TRADABLE: [Index;2] = [const {Index::new()};2];
    let source = usize::from(crate::equipment_catalog::active().is_some());
    let masterable = MASTERABLE[source].get_or_init(|| mastery_view::masterable_ids().collect());
    let tradable = TRADABLE[source].get_or_init(|| {
        super::all_definitions()
            .values()
            .flat_map(|definition| definition.2.iter().map(|(id, _)| *id))
            .chain(
                include_str!("item_catalog/mastery-direct-trades.tsv")
                    .lines()
                    .filter_map(|row| row.split_once('\t').map(|(id, _)| id)),
            )
            .collect()
    });
    let mut result = BTreeMap::new();
    let equipped = equipped_ids(snapshot);
    let mastered: BTreeSet<_> = mastery::tracked_with_catalog(snapshot, |id| {
        let status = mastery_view::mastery_equipment_status(id);
        (status.mastery_cap, status.mastery_xp_per_rank)
    })
    .into_iter()
    .filter_map(|row| match (row.mastery_rank, row.max_rank) {
        (Some(rank), Some(max)) if rank >= max => Some(row.item_type),
        _ => None,
    })
    .collect();
    let mut instances = BTreeSet::new();
    for (category, entries) in snapshot.as_object().into_iter().flatten() {
        let category = category.as_str();
        let gear = equipment_collection(category);
        for entry in entries.as_array().into_iter().flatten() {
            let Some(id) = entry["ItemType"]
                .as_str()
                .filter(|id| id.starts_with("/Lotus/"))
            else {
                continue;
            };
            let instance = instance_id(&entry["ItemId"]);
            if instance.is_some_and(|instance| !instances.insert((id, instance))) {
                continue;
            }
            let installed = instance
                .filter(|id| equipped.contains(id))
                .map(|_| true)
                .or_else(|| {
                    explicit_flag(
                        entry,
                        &[
                            "Equipped",
                            "IsEquipped",
                            "Installed",
                            "IsInstalled",
                            "InUse",
                        ],
                    )
                })
                .or_else(|| {
                    matches!(
                        category,
                        "MiscItems"
                            | "Recipes"
                            | "LevelKeys"
                            | "RawUpgrades"
                            | "Consumables"
                            | "FusionTreasures"
                            | "KubrowPetPrints"
                    )
                    .then_some(false)
                });
            let ranked = if gear {
                ranked(entry, category)
            } else {
                Some(false)
            };
            let reserved = ranked == Some(true) || installed == Some(true);
            let bound = explicit_flag(entry, &["AccountBound", "IsAccountBound"]) == Some(true)
                || entry["ModularParts"].is_array()
                || category == "KubrowPets";
            let traded = if bound {
                Some(false)
            } else {
                explicit_flag(
                    entry,
                    &["Tradable", "Tradeable", "IsTradable", "IsTradeable"],
                )
                .or_else(|| tradable.contains(id).then_some(true))
            };
            let facts = result.entry((category, id)).or_insert(Facts {
                equipment_reserved: 0,
                equipment_complete: true,
                mastery_pending: (gear || masterable.contains(id)) && !mastered.contains(id),
                tradable: traded,
            });
            facts.equipment_reserved += u64::from(reserved);
            facts.equipment_complete &= reserved || (ranked.is_some() && installed.is_some());
            facts.tradable = match (facts.tradable, traded) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            };
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_distinct_ranked_and_equipped_copies_and_never_guesses_missing_evidence() {
        let weapon = "/Lotus/Weapons/ClanTech/Energy/VandalElectroProd";
        let unknown = "/Lotus/Weapon/Unknown";
        let arcane = "/Lotus/Arcane/Fixture";
        let item = |id, instance, xp, equipped| json!({"ItemType": id, "ItemId": {"$oid": instance}, "XP": xp, "Equipped": equipped});
        let snapshot = json!({
            "Melee": [
                item(weapon, "ranked", Some(900), Some(true)),
                item(weapon, "ranked", Some(900), Some(true)),
                item(weapon, "equipped", Some(0), Some(true)),
                item(weapon, "spare", Some(0), Some(false)),
                item(unknown, "unknown", None, None),
            ],
            "Arcanes": [
                {"ItemType": arcane, "ItemId": "arcane-used", "Equipped": false, "Tradable": true},
                {"ItemType": arcane, "ItemId": "arcane-spare", "Equipped": false, "Tradable": true},
            ],
            "Suits": [{"ItemType":"/Lotus/Suit/Fixture","Configs":[{"PvpUpgrades":["arcane-used"]}]}],
            "XPInfo": [{"ItemType": weapon, "XP": 450000}],
        });
        let facts = project(&snapshot);
        assert_eq!(
            serde_json::to_value(facts.get(&("Melee", weapon))).unwrap(),
            json!({
                "equipment_reserved": "2", "equipment_complete": true, "mastery_pending": false,
                "tradable": true,
            })
        );
        assert_eq!(
            serde_json::to_value(facts.get(&("Melee", unknown))).unwrap(),
            json!({
                "equipment_reserved": "0", "equipment_complete": false, "mastery_pending": true,
                "tradable": null,
            })
        );
        assert_eq!(
            serde_json::to_value(facts.get(&("Arcanes", arcane))).unwrap(),
            json!({
                "equipment_reserved": "1", "equipment_complete": true, "mastery_pending": false,
                "tradable": true,
            })
        );
    }

    #[test]
    fn marks_all_assembled_builds_bound_and_uses_exact_tradeable_set_parts() {
        let part = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeBlueprint";
        let snapshot = json!({"Recipes":[{"ItemType":part,"ItemCount":2}]});
        let facts = project(&snapshot);
        assert_eq!(
            serde_json::to_value(facts.get(&("Recipes", part))).unwrap(),
            json!({
                "equipment_reserved": "0", "equipment_complete": true, "mastery_pending": false,
                "tradable": true,
            })
        );
        assert_eq!(
            serde_json::to_value(Facts::bound()).unwrap()["tradable"],
            false
        );
    }
}
