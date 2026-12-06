use serde_json::Value;
pub mod drops;
pub mod foundry;
pub mod goal_file;
pub mod icon_catalog;
pub mod icons;
pub mod incarnon;
pub mod items;
pub mod market;
pub mod mastery;
pub mod mastery_roadmap;
#[cfg(windows)]
pub mod overlay;
pub mod recipes;
pub mod relics;
#[cfg(windows)]
pub mod reward_frame;
pub mod reward_match;
pub mod riven_grade;
pub mod rivens;
pub mod stats;
pub mod syndicates;
pub mod trade_history;
pub mod world;
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
const ENVELOPES: &[&str] = &[
    "InventoryJson",
    "inventoryJson",
    "inventory_json",
    "payload",
    "data",
];
const CATEGORIES: &[(&str, bool)] = &[
    ("Suits", false),
    ("LongGuns", false),
    ("Pistols", false),
    ("Melee", false),
    ("Sentinels", false),
    ("Upgrades", false),
    ("MiscItems", true),
    ("Recipes", true),
    ("LevelKeys", true),
    ("RawUpgrades", true),
    ("Consumables", true),
];
const EXTRA_CATEGORIES: &[(&str, bool)] = &[
    ("SentinelWeapons", false),
    ("SpaceSuits", false),
    ("SpaceGuns", false),
    ("SpaceMelee", false),
    ("OperatorAmps", false),
    ("MechSuits", false),
    ("Hoverboards", false),
    ("MoaPets", false),
    ("KubrowPets", false),
    ("KubrowPetPrints", false),
    ("Arcanes", true),
    ("FusionTreasures", true),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    modified: SystemTime,
}

fn stamp(meta: fs::Metadata) -> std::io::Result<Stamp> {
    Ok(Stamp {
        size: meta.len(),
        modified: meta.modified()?,
    })
}

#[derive(Default)]
pub struct Inventory {
    pub rows: Vec<(String, String, u64)>,
    pub rivens: Vec<rivens::Riven>,
    snapshot: Value,
    accepted: Option<(PathBuf, Stamp)>,
}

impl Inventory {
    pub fn export_json(&self, writer: impl std::io::Write) -> Result<(), String> {
        if self.accepted.is_none() {
            return Err("Aucun inventaire chargé".into());
        }
        serde_json::to_writer_pretty(writer, &self.snapshot).map_err(|error| error.to_string())
    }

    pub fn stamp_for(&self, path: &Path) -> Option<Stamp> {
        self.accepted
            .as_ref()
            .filter(|(source, _)| source == path)
            .map(|(_, stamp)| *stamp)
    }

    pub fn snapshot(&self) -> &Value {
        &self.snapshot
    }

    pub fn modified(&self) -> Option<SystemTime> {
        self.accepted.as_ref().map(|(_, stamp)| stamp.modified)
    }

    pub fn load(path: &Path, previous: Option<Stamp>) -> Result<Option<Self>, String> {
        let current = fs::metadata(path)
            .and_then(stamp)
            .map_err(|e| e.to_string())?;
        if previous == Some(current) {
            return Ok(None);
        }
        if current.size > MAX_BYTES {
            return Err("Fichier supérieur à 16 Mio".into());
        }
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let after = fs::metadata(path)
            .and_then(stamp)
            .map_err(|e| e.to_string())?;
        if current != after || bytes.len() as u64 != after.size {
            return Err("Le fichier est en cours de modification".into());
        }
        let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        let value = unwrap_snapshot(serde_json::from_slice(json).map_err(|e| e.to_string())?)?;
        let rows = inventory_rows(&value)?;
        let rivens = rivens::project(&value)?;
        Ok(Some(Self {
            rows,
            rivens,
            snapshot: value,
            accepted: Some((path.to_owned(), after)),
        }))
    }

    #[cfg(test)]
    fn refresh(&mut self, path: &Path) -> Result<bool, String> {
        let Some(next) = Self::load(path, self.stamp_for(path))? else {
            return Ok(false);
        };
        *self = next;
        Ok(true)
    }
}

fn unwrap_snapshot(mut value: Value) -> Result<Value, String> {
    for depth in 0..=4 {
        if CATEGORIES
            .iter()
            .chain(EXTRA_CATEGORIES)
            .any(|(key, _)| value.get(key).is_some())
        {
            return Ok(value);
        }
        let next = ENVELOPES
            .iter()
            .find_map(|key| value.as_object_mut()?.remove(*key))
            .ok_or("Aucune collection d’inventaire reconnue")?;
        if depth == 4 {
            break;
        }
        value = match next {
            Value::String(json) => serde_json::from_str(&json).map_err(|e| e.to_string())?,
            other => other,
        };
    }
    Err("Trop de niveaux d’enveloppes dans l’inventaire".into())
}

fn inventory_rows(value: &Value) -> Result<Vec<(String, String, u64)>, String> {
    let mut counts = BTreeMap::<(&str, &str), u64>::new();
    let mut instances = HashSet::new();
    for (strict, categories) in [(true, CATEGORIES), (false, EXTRA_CATEGORIES)] {
        for &(category, stacked) in categories {
            let Some(entries) = value.get(category) else {
                continue;
            };
            let Some(entries) = entries.as_array() else {
                if strict {
                    return Err(format!("{category} doit être une liste"));
                }
                continue;
            };
            for entry in entries {
                let Some(id) = entry["ItemType"].as_str().filter(|s| !s.trim().is_empty()) else {
                    if strict {
                        return Err(format!("Identifiant manquant dans {category}"));
                    }
                    continue;
                };
                let quantity = match (stacked, entry.get("ItemCount")) {
                    (true, Some(quantity)) => match quantity.as_u64() {
                        Some(value) => value,
                        None if strict => return Err(format!("Quantité invalide dans {category}")),
                        None => continue,
                    },
                    _ => 1,
                };
                if let Some(instance) = entry["ItemId"]["$oid"]
                    .as_str()
                    .or_else(|| entry["ItemId"].as_str())
                    .filter(|s| !s.is_empty())
                {
                    if !instances.insert((id, instance)) {
                        continue;
                    }
                }
                let total = counts.entry((category, id)).or_default();
                *total = total
                    .checked_add(quantity)
                    .ok_or("Quantité totale trop élevée")?;
            }
        }
    }
    Ok(counts
        .into_iter()
        .map(|((category, id), quantity)| (category.to_owned(), id.to_owned(), quantity))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_rows(bytes: &[u8]) -> Result<Vec<(String, String, u64)>, String> {
        inventory_rows(&unwrap_snapshot(
            serde_json::from_slice(bytes).map_err(|e| e.to_string())?,
        )?)
    }
    use std::{
        env, fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn wrapped_inventory_preserves_exact_quantities_and_rejects_unrelated_json() {
        let body = r#"{"MiscItems":[{"ItemType":"Ferrite","ItemCount":9007199254740993}]}"#;
        let value = serde_json::json!({"payload": {"InventoryJson": body}});
        let rows = parse_rows(&value.to_string().into_bytes()).unwrap();
        assert_eq!(
            rows,
            [("MiscItems".into(), "Ferrite".into(), 9_007_199_254_740_993)]
        );
        assert!(parse_rows(br#"{"data":{"other":[]}}"#).is_err());
    }

    #[test]
    fn projects_extra_gear_without_counting_a_mirrored_instance_twice() {
        let rows = parse_rows(
            br#"{
          "Upgrades":[{"ItemType":"Arcane","ItemId":{"$oid":"123"}}],
          "Arcanes":[{"ItemType":"Arcane","ItemId":{"$oid":"123"}},
            {"ItemType":"SeparateArcane","ItemCount":2},{"ItemType":"Invalid","ItemCount":-1}],
          "KubrowPets":[{"ItemType":"Kavat","ItemId":"456"},{"ItemType":"Kavat","ItemId":"789"}],
          "SpaceGuns":[{"ItemType":"Archgun"},{}],
          "Hoverboards":null
        }"#,
        )
        .unwrap();
        assert_eq!(
            rows,
            [
                ("Arcanes".into(), "SeparateArcane".into(), 2),
                ("KubrowPets".into(), "Kavat".into(), 2),
                ("SpaceGuns".into(), "Archgun".into(), 1),
                ("Upgrades".into(), "Arcane".into(), 1),
            ]
        );
    }

    #[test]
    fn invalid_rewrite_preserves_stock_and_a_valid_rewrite_replaces_it() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "wfhelper-rust-{}-{unique}.json",
            std::process::id()
        ));
        fs::write(&path, r#"{"MiscItems":[{"ItemType":"Ferrite","ItemCount":2},{"ItemType":"Ferrite","ItemCount":3}],"Suits":[{"ItemType":"Excalibur"}]}"#).unwrap();
        let mut inventory = Inventory::default();
        assert_eq!(inventory.refresh(&path), Ok(true));
        assert_eq!(inventory.rows[0], ("MiscItems".into(), "Ferrite".into(), 5));
        assert_eq!(inventory.refresh(&path), Ok(false));
        fs::write(&path, r#"{"MiscItems":["#).unwrap();
        assert!(inventory.refresh(&path).is_err());
        assert_eq!(inventory.rows[0].2, 5);
        let mut exported = Vec::new();
        inventory.export_json(&mut exported).unwrap();
        let snapshot: Value = serde_json::from_slice(&exported).unwrap();
        assert_eq!(snapshot["MiscItems"][0]["ItemCount"], 2);
        // An explicitly selected export can have a UTF-8 BOM (for example PowerShell 5.1).
        fs::write(
            &path,
            b"\xef\xbb\xbf{\"MiscItems\":[{\"ItemType\":\"Ferrite\",\"ItemCount\":90}]}",
        )
        .unwrap();
        assert_eq!(inventory.refresh(&path), Ok(true));
        assert_eq!(inventory.rows[0].2, 90);
        fs::remove_file(path).unwrap();
    }
}
