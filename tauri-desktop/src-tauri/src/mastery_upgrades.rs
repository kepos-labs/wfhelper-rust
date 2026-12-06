#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn helminth_matches_base_frames_and_distinguishes_unreported_data() {
        let mag = "/Lotus/Powersuits/Mag/Mag";
        let volt = "/Lotus/Powersuits/Volt/Volt";
        let ash = "/Lotus/Powersuits/Ash/Ash";
        let snapshot = json!({"InfestedFoundry":{"ConsumedSuits":[
            {"s":mag},{"s":"","ItemType":volt},{"ItemType":mag}
        ]}});
        let consumed = consumed_suits(&snapshot).unwrap();
        assert_eq!(subsumed(Some(&consumed), mag, "Mag"), Some(true));
        assert_eq!(subsumed(Some(&consumed), volt, "Volt"), Some(true));
        assert_eq!(subsumed(Some(&consumed), ash, "Ash"), Some(false));
        assert_eq!(
            subsumed(
                Some(&consumed),
                "/Lotus/Powersuits/Mag/MagPrime",
                "Mag Prime"
            ),
            None
        );
        assert_eq!(
            subsumed(consumed_suits(&json!({})).as_ref(), ash, "Ash"),
            None
        );
    }

    #[test]
    fn helminth_matches_known_variant_and_component_families_like_upstream() {
        let nyx = "/Lotus/Powersuits/Jade/Jade";
        let prime = "/Lotus/Powersuits/Jade/NyxPrime";
        let rhino = "/Lotus/Powersuits/Rhino/Rhino";
        for alias in [prime, "/Lotus/Types/Recipes/WarframeRecipes/NyxPrimeHelmetBlueprint",
            "/Lotus/Types/Recipes/WarframeRecipes/NyxSystemsBlueprint"] {
            let consumed = BTreeSet::from([alias]);
            assert_eq!(subsumed(Some(&consumed), nyx, "Nyx"), Some(true), "{alias}");
            assert_eq!(subsumed(Some(&consumed), prime, "Nyx Prime"), None);
            assert_eq!(subsumed(Some(&consumed), rhino, "Rhino"), Some(false));
        }
    }

    #[test]
    fn shard_stock_preserves_copy_slots_tauforged_and_unknown_installed() {
        let mag = "/Lotus/Powersuits/Mag/Mag";
        let snapshot = json!({
            "Suits":[
                {"ItemType":mag,"ItemId":{"$oid":"opaque-1"},"ArchonCrystalUpgrades":[
                    {"Color":"ACC_RED"}, {}, {"Color":"ACC_BLUE_MYTHIC","UpgradeType":"/Test/ArchonCrystalUpgradeWarframeHealthMaxMythic"}
                ]},
                {"ItemType":mag,"ItemId":{"$oid":"opaque-2"},"ArchonCrystalUpgrades":[
                    {"Color":"ACC_RED","UpgradeType":"/Test/ArchonCrystalUpgradeWarframeAbilityStrengthMythic"},
                    {"Color":"ACC_FUTURE","UpgradeType":"/Test/Unknown"}
                ]},
                {"ItemType":"/Lotus/Powersuits/Ash/Ash","ArchonCrystalUpgrades":[{}]}
            ],
            "MiscItems":[
                {"ItemType":"/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalAmar","ItemCount":9007199254740993_u64},
                {"ItemType":"/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystalBorealMythic","ItemCount":1}
            ]
        });
        let summary = shard_summary(&snapshot).unwrap();
        let result = serde_json::to_value(summary).unwrap();
        assert_eq!(result["installed"], 4);
        assert_eq!(result["unknown_installed"], 1);
        assert_eq!(result["unsocketed"], "9007199254740994");
        assert_eq!(result["suits_with_shards"], 2);
        assert_eq!(result["stock"][0]["kind"], "crimson");
        assert_eq!(result["stock"][0]["holders"][0]["copy"], 1);
        assert_eq!(result["stock"][0]["total"], "9007199254740994");
        assert_eq!(result["stock"][1]["tauforged"], true);
        assert_eq!(result["stock"][1]["holders"][0]["copy"], 2);
        assert_eq!(result["copies"][mag][0]["slots"][1], Value::Null);
        assert_eq!(result["copies"][mag][0]["slots"][2]["effect"], "Health Max");
        assert_eq!(result["copies"][mag][1]["slots"][1]["kind"], Value::Null);
        assert!(!result.to_string().contains("opaque-"));
        assert!(shard_summary(&json!({})).is_none());
    }
}
use crate::item_catalog;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const COLORS: [(&str, &str, &str); 6] = [
    ("crimson", "ACC_RED", "Amar"),
    ("amber", "ACC_YELLOW", "Nira"),
    ("azure", "ACC_BLUE", "Boreal"),
    ("emerald", "ACC_GREEN", "Green"),
    ("topaz", "ACC_ORANGE", "Orange"),
    ("violet", "ACC_PURPLE", "Violet"),
];

const LOOSE_PREFIX: &str = "/Lotus/Types/Gameplay/NarmerSorties/ArchonCrystal";

pub(super) fn consumed_suits(snapshot: &Value) -> Option<BTreeSet<&str>> {
    let rows = snapshot["InfestedFoundry"]["ConsumedSuits"].as_array()?;
    Some(
        rows.iter()
            .filter_map(|row| {
                row["s"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .or_else(|| row["ItemType"].as_str().filter(|id| !id.is_empty()))
            })
            .collect(),
    )
}

fn frame_label(name: &str) -> String {
    let name = name.trim().to_lowercase();
    let name = name.strip_prefix("schéma · ").unwrap_or(&name);
    let name = name.strip_suffix(" blueprint").unwrap_or(name);
    [
        " - châssis", " - neuroptiques", " - systèmes",
        " chassis", " neuroptics", " systems",
    ]
    .iter()
    .find_map(|suffix| name.strip_suffix(suffix))
    .unwrap_or(name)
    .trim()
    .to_owned()
}

fn base_frame(label: &str) -> &str {
    [" prime", " umbra", " dex"]
        .iter()
        .find_map(|suffix| label.strip_suffix(suffix))
        .unwrap_or(label)
}

pub(super) fn subsumed(consumed: Option<&BTreeSet<&str>>, id: &str, name: &str) -> Option<bool> {
    let label = frame_label(name);
    if base_frame(&label) != label {
        return None;
    }
    let consumed = consumed?;
    Some(
        consumed.contains(id)
            || consumed.iter().any(|id| base_frame(&frame_label(item_catalog::name(id))) == label),
    )
}

#[derive(Serialize)]
pub(super) struct ShardSummary {
    installed: usize,
    unknown_installed: usize,
    unsocketed: String,
    suits_with_shards: usize,
    stock: Vec<ShardStock>,
    copies: BTreeMap<String, Vec<ShardCopy>>,
}

#[derive(Serialize)]
struct ShardCopy {
    slots: Vec<Option<Socket>>,
}

#[derive(Serialize)]
struct Socket {
    kind: Option<&'static str>,
    tauforged: bool,
    effect: Option<String>,
}

#[derive(Serialize)]
struct ShardStock {
    kind: &'static str,
    tauforged: bool,
    installed: usize,
    unsocketed: String,
    total: String,
    image: Option<String>,
    fallback_image: Option<String>,
    holders: Vec<Holder>,
}

#[derive(Serialize)]
struct Holder {
    item_type: String,
    name: String,
    copy: usize,
    count: usize,
}

fn effect_name(value: &str) -> String {
    let leaf = value.rsplit('/').next().unwrap_or(value);
    let leaf = leaf.strip_prefix("ArchonCrystalUpgrade").unwrap_or(leaf);
    let leaf = leaf.strip_prefix("Warframe").unwrap_or(leaf);
    let leaf = leaf.strip_suffix("Mythic").unwrap_or(leaf);
    let mut name = String::new();
    let mut chars = leaf.chars().peekable();
    let mut previous: Option<char> = None;
    while let Some(current) = chars.next() {
        if current.is_uppercase()
            && previous.is_some_and(|c| {
                c.is_lowercase()
                    || c.is_numeric()
                    || (c.is_uppercase() && chars.peek().is_some_and(|next| next.is_lowercase()))
            })
        {
            name.push(' ');
        }
        name.push(current);
        previous = Some(current);
    }
    name
}

pub(super) fn shard_summary(snapshot: &Value) -> Option<ShardSummary> {
    let suits = snapshot["Suits"].as_array();
    let items = snapshot["MiscItems"].as_array();
    if suits.is_none() && items.is_none() {
        return None;
    }

    let mut installed = 0;
    let mut unknown_installed = 0;
    let mut suits_with_shards = 0;
    let mut copies = BTreeMap::<String, Vec<ShardCopy>>::new();
    let mut stock = BTreeMap::<(usize, bool), Vec<Holder>>::new();
    for suit in suits.into_iter().flatten() {
        let Some(id) = suit["ItemType"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        let Some(upgrades) = suit["ArchonCrystalUpgrades"].as_array() else {
            continue;
        };
        let mut per_kind = BTreeMap::<(usize, bool), usize>::new();
        let slots: Vec<_> = upgrades
            .iter()
            .map(|upgrade| {
                let raw = upgrade["Color"].as_str().unwrap_or_default();
                let effect = upgrade["UpgradeType"]
                    .as_str()
                    .filter(|value| !value.is_empty());
                let color = raw.strip_suffix("_MYTHIC").unwrap_or(raw);
                let index = COLORS.iter().position(|(_, code, _)| color == *code);
                if effect.is_none() && index.is_none() {
                    return None;
                }
                let tauforged = raw.ends_with("_MYTHIC")
                    || effect.is_some_and(|value| value.ends_with("Mythic"));
                installed += 1;
                if let Some(index) = index {
                    *per_kind.entry((index, tauforged)).or_default() += 1;
                } else {
                    unknown_installed += 1;
                }
                Some(Socket {
                    kind: index.map(|index| COLORS[index].0),
                    tauforged,
                    effect: effect.map(effect_name),
                })
            })
            .collect();
        if slots.iter().all(Option::is_none) {
            continue;
        }
        let holders = copies.entry(id.into()).or_default();
        holders.push(ShardCopy { slots });
        suits_with_shards += 1;
        for (kind, count) in per_kind {
            stock.entry(kind).or_default().push(Holder {
                item_type: id.into(),
                name: item_catalog::name(id).into(),
                copy: holders.len(),
                count,
            });
        }
    }

    let mut loose = BTreeMap::<(usize, bool), u128>::new();
    for item in items.into_iter().flatten() {
        let Some(id) = item["ItemType"]
            .as_str()
            .and_then(|id| id.strip_prefix(LOOSE_PREFIX))
        else {
            continue;
        };
        let Some(count) = item["ItemCount"].as_u64().filter(|count| *count > 0) else {
            continue;
        };
        let leaf = id.strip_suffix("Mythic").unwrap_or(id);
        if let Some(index) = COLORS.iter().position(|(_, _, suffix)| leaf == *suffix) {
            let key = (index, id != leaf);
            *loose.entry(key).or_default() += u128::from(count);
            stock.entry(key).or_default();
        }
    }

    let stock = stock
        .into_iter()
        .map(|((index, tauforged), mut holders)| {
            holders.sort_by(|a, b| {
                b.count
                    .cmp(&a.count)
                    .then(a.name.cmp(&b.name))
                    .then(a.copy.cmp(&b.copy))
            });
            let installed: usize = holders.iter().map(|holder| holder.count).sum();
            let unsocketed = loose.get(&(index, tauforged)).copied().unwrap_or_default();
            let (kind, _, leaf) = COLORS[index];
            let id = format!(
                "{LOOSE_PREFIX}{leaf}{}",
                if tauforged { "Mythic" } else { "" }
            );
            let metadata = item_catalog::presentation(&id);
            ShardStock {
                kind,
                tauforged,
                installed,
                unsocketed: unsocketed.to_string(),
                total: (unsocketed + installed as u128).to_string(),
                image: metadata.image,
                fallback_image: metadata.fallback_image,
                holders,
            }
        })
        .collect();
    Some(ShardSummary {
        installed,
        unknown_installed,
        unsocketed: loose.values().sum::<u128>().to_string(),
        suits_with_shards,
        stock,
        copies,
    })
}
