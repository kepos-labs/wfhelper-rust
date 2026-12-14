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
    collections::{hash_map::RandomState, BTreeMap, HashSet},
    fs::{self, File},
    hash::BuildHasher,
    io::Read,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::SystemTime,
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ALECA_BYTES: u64 = 50 * 1024 * 1024;

pub fn is_aleca_cache(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("lastData.dat"))
}

fn decode_aleca_cache(bytes: &mut [u8]) -> Result<&[u8], String> {
    use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};

    // Fixed format parameters from WFHelper 2.1.1's AlecaFrame importer.
    const KEY: &[u8; 16] = b"LEO-ALEC\x09EO-ALEC";
    const IV: &[u8; 16] = b"12FGB36-LE3-q=9\0";
    cbc::Decryptor::<aes::Aes128>::new(KEY.into(), IV.into())
        .decrypt_padded_mut::<Pkcs7>(bytes)
        .map_err(|_| "Cache AlecaFrame illisible ou incomplet.".into())
}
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

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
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

pub struct ModularBuild {
    pub key: String,
    pub category: String,
    pub chassis: String,
    pub kind: &'static str,
    pub parts: Vec<String>,
}

impl ModularBuild {
    pub fn defining_part(&self) -> Option<&str> {
        self.parts.iter().find_map(|part| {
            let path = part.to_ascii_lowercase();
            let matches = match self.kind {
                "Kitgun" => path.contains("/barrel/") || path.contains("/barrels/"),
                "Zaw" => path.contains("/tip/") || path.contains("/tips/"),
                "Amp" => path.contains("/barrel/"),
                "K-Drive" => path.ends_with("deck"),
                "Moa" => path.contains("moapethead"),
                "Hound" => path.contains("zanukapetparthead"),
                _ => false,
            };
            matches.then_some(part.as_str())
        })
    }

    fn from_entry(
        category: &str,
        chassis: &str,
        instance: Option<&str>,
        index: usize,
        entry: &Value,
    ) -> Option<Self> {
        let kind = match category {
            "LongGuns" | "Pistols" => "Kitgun",
            "Melee" => "Zaw",
            "OperatorAmps" => "Amp",
            "Hoverboards" => "K-Drive",
            "MoaPets" if chassis.to_ascii_lowercase().contains("/zanukapets/") => "Hound",
            "MoaPets" => "Moa",
            "KubrowPets" => "Compagnon",
            _ => return None,
        };
        let parts: Vec<_> = entry["ModularParts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|part| !part.trim().is_empty())
            .map(str::to_owned)
            .collect();
        if parts.is_empty() && !matches!(category, "Hoverboards" | "MoaPets") {
            return None;
        }
        let key = match instance {
            Some(id) => serde_json::json!([category, chassis, id]),
            None => serde_json::json!([category, chassis, index, parts]),
        }
        .to_string();
        Some(Self {
            key,
            category: category.into(),
            chassis: chassis.into(),
            kind,
            parts,
        })
    }
}

type StockRows = Vec<(String, String, u64)>;

#[derive(Default)]
pub struct Inventory {
    pub rows: StockRows,
    pub modular_builds: Vec<ModularBuild>,
    pub rivens: Vec<rivens::Riven>,
    snapshot: Value,
    accepted: Option<(PathBuf, Stamp)>,
    snapshot_sha256: Option<String>,
}

impl Inventory {
    pub fn export_json(&self, writer: impl std::io::Write) -> Result<(), String> {
        if self.accepted.is_none() {
            return Err("Aucun inventaire chargé".into());
        }
        serde_json::to_writer_pretty(writer, &self.snapshot).map_err(|error| error.to_string())
    }

    /// Path of the last successfully parsed snapshot.
    pub fn source_path(&self) -> Option<&Path> {
        self.accepted.as_ref().map(|(source, _)| source.as_path())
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

    pub fn snapshot_sha256(&self) -> Option<&str> {
        self.snapshot_sha256.as_deref()
    }

    pub fn modified(&self) -> Option<SystemTime> {
        self.accepted.as_ref().map(|(_, stamp)| stamp.modified)
    }

    /// Opaque token for the accepted source and stamp, scoped to this process.
    pub fn revision(&self) -> Option<String> {
        static REVISION_HASH: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        self.accepted
            .as_ref()
            .map(|accepted| format!("{:016x}", REVISION_HASH.hash_one(accepted)))
    }

    pub fn load(path: &Path, previous: Option<Stamp>) -> Result<Option<Self>, String> {
        let current = fs::metadata(path)
            .and_then(stamp)
            .map_err(|e| e.to_string())?;
        if previous == Some(current) {
            return Ok(None);
        }
        let aleca = is_aleca_cache(path);
        let limit = if aleca { MAX_ALECA_BYTES } else { MAX_BYTES };
        if current.size > limit {
            return Err(format!("Fichier supérieur à {} Mio", limit / (1024 * 1024)));
        }
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        let after = fs::metadata(path)
            .and_then(stamp)
            .map_err(|e| e.to_string())?;
        if current != after || bytes.len() as u64 != after.size {
            return Err("Le fichier est en cours de modification".into());
        }
        let content = if aleca { decode_aleca_cache(&mut bytes)? } else { &bytes };
        let json = content.strip_prefix(b"\xef\xbb\xbf").unwrap_or(content);
        let value = unwrap_snapshot(serde_json::from_slice(json).map_err(|e| e.to_string())?)?;
        let (rows, modular_builds) = project_inventory(&value)?;
        let rivens = rivens::project(&value)?;
        let snapshot_sha256 = (!aleca).then(|| {
            use sha2::{Digest, Sha256};
            let mut hex = String::with_capacity(64);
            for byte in Sha256::digest(&bytes) {
                use std::fmt::Write;
                let _ = write!(hex, "{byte:02x}");
            }
            hex
        });
        Ok(Some(Self {
            rows,
            modular_builds,
            rivens,
            snapshot: value,
            accepted: Some((path.to_owned(), after)),
            snapshot_sha256,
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
            .any(|(key, _)| value.get(key).is_some_and(Value::is_array))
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

pub fn is_inventory_arcane(id: &str) -> bool {
    id.starts_with("/Lotus/") && id.split('/').any(|part| {
        ["arcane", "arcanes", "cosmeticenhancer", "cosmeticenhancers"]
            .iter().any(|name| part.eq_ignore_ascii_case(name))
    })
}

/// WFCD 1.1276.6 mod families also include augments, stances and precepts.
/// Upgrades contains other objects (arcanes, Focus, etc.) as well.
pub fn is_inventory_mod(id: &str) -> bool {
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

/// A missing count means one copy. Preserve explicit zero and reject malformed counts.
pub fn inventory_stack_quantity(entry: &Value) -> Option<u64> {
    entry.get("ItemCount").map_or(Some(1), Value::as_u64)
}

fn project_inventory(value: &Value) -> Result<(StockRows, Vec<ModularBuild>), String> {
    let mut builds = Vec::new();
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
            for (index, entry) in entries.iter().enumerate() {
                let Some(id) = entry["ItemType"].as_str().filter(|s| !s.trim().is_empty()) else {
                    if strict {
                        return Err(format!("Identifiant manquant dans {category}"));
                    }
                    continue;
                };
                // Electron 06fa6897 parseInventory counts physical copies for
                // ranked mods and arcanes, never the material consumed by fusion.
                let quantity = if stacked || (category == "Upgrades"
                    && (is_inventory_mod(id) || is_inventory_arcane(id))) {
                    match inventory_stack_quantity(entry) {
                        Some(value) => value,
                        None if strict => return Err(format!("Quantité invalide dans {category}")),
                        None => continue,
                    }
                } else {
                    1
                };
                let instance = entry["ItemId"]["$oid"]
                    .as_str()
                    .or_else(|| entry["ItemId"].as_str())
                    .filter(|s| !s.is_empty());
                if instance.is_some_and(|instance| !instances.insert((id, instance))) {
                    continue;
                }
                if let Some(build) = ModularBuild::from_entry(category, id, instance, index, entry) {
                    builds.push(build);
                }
                let total = counts.entry((category, id)).or_default();
                *total = total
                    .checked_add(quantity)
                    .ok_or("Quantité totale trop élevée")?;
            }
        }
    }
    let rows = counts
        .into_iter()
        .map(|((category, id), quantity)| (category.to_owned(), id.to_owned(), quantity))
        .collect();
    Ok((rows, builds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_rows(bytes: &[u8]) -> Result<Vec<(String, String, u64)>, String> {
        project_inventory(&unwrap_snapshot(
            serde_json::from_slice(bytes).map_err(|e| e.to_string())?,
        )?).map(|(rows, _)| rows)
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
    fn upgrade_mod_stacks_preserve_zero_and_count_mirrored_instances_once() {
        let id = "/Lotus/Upgrades/Mods/Shotgun/DualStat/AcceleratedBlastMod";
        let augment = "/Lotus/Powersuits/Devourer/DevourerPassiveAugmentCard";
        let arcane = "/Lotus/Upgrades/CosmeticEnhancers/Arcanes/Test";
        let snapshot = serde_json::json!({
            "Upgrades":[
                {"ItemType":id,"ItemCount":2,"Rank":3},
                {"ItemType":id,"ItemId":{"$oid":"a"},"ItemCount":4},
                {"ItemType":id,"ItemId":"a","ItemCount":4},
                {"ItemType":id,"ItemId":"b"},
                {"ItemType":augment,"ItemCount":0},
                {"ItemType":arcane,"ItemCount":8}
            ],
            "RawUpgrades":[
                {"ItemType":id,"ItemId":"a","ItemCount":4},
                {"ItemType":id,"ItemCount":5}
            ],
            "Suits":[{"ItemType":"/Lotus/Powersuits/Test","ItemCount":4}]
        });
        let (rows, _) = project_inventory(&snapshot).unwrap();
        assert_eq!(rows, [
            ("RawUpgrades".into(), id.into(), 5),
            ("Suits".into(), "/Lotus/Powersuits/Test".into(), 1),
            ("Upgrades".into(), augment.into(), 0),
            ("Upgrades".into(), arcane.into(), 8),
            ("Upgrades".into(), id.into(), 7),
        ]);
    }

    #[test]
    fn upgrade_mod_stacks_reject_invalid_or_overflowing_totals() {
        let id = "/Lotus/Upgrades/Mods/Test";
        for count in [serde_json::json!(-1), serde_json::json!(1.5), serde_json::json!(u64::MAX)] {
            let snapshot = serde_json::json!({"Upgrades":[
                {"ItemType":id,"ItemCount":count},{"ItemType":id}
            ]});
            assert!(project_inventory(&snapshot).is_err());
        }
    }

    #[test]
    fn a_partial_optional_collection_does_not_replace_the_inventory() {
        assert!(parse_rows(br#"{"Arcanes":null,"SpaceGuns":{}}"#).is_err());
        assert_eq!(
            parse_rows(br#"{"Arcanes":null,"payload":{"Suits":[{"ItemType":"Excalibur"}]}}"#).unwrap(),
            [("Suits".into(), "Excalibur".into(), 1)],
        );
        assert!(parse_rows(br#"{"Suits":[],"MiscItems":{}}"#).is_err());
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
    fn inventory_keeps_two_modular_builds_of_the_same_chassis_distinct() {
        // IDs from the v2.1.1 built modular equipment and detailKeys fixtures.
        let chassis = "/Lotus/Weapons/SolarisUnited/Secondary/LotusModularSecondary";
        let chamber_b = "/Lotus/Weapons/SolarisUnited/Secondary/SUModularSecondarySet1/Barrel/SUModularSecondaryBarrelBPart";
        let chamber_a = "/Lotus/Weapons/SolarisUnited/Secondary/SUModularSecondarySet1/Barrel/SUModularSecondaryBarrelAPart";
        let grip = "/Lotus/Weapons/SolarisUnited/Secondary/SUModularSecondarySet1/Clip/SUModularCapIClipPart";
        let hound = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetPowerSuit";
        let kitgun = serde_json::json!({"ItemType":chassis, "ItemId":{"$oid":"aaa"}, "ModularParts":[grip,chamber_b]});
        let fixture = serde_json::json!({
            "Pistols": [kitgun.clone(), {"ItemType":chassis, "ItemId":"bbb", "ModularParts":[chamber_a]},kitgun],
            "MoaPets": [{"ItemType":hound, "ItemId":"h1"}],
            "MiscItems": [{"ItemType":grip, "ItemCount":2}]
        });
        let (stock, builds) = project_inventory(&fixture).unwrap();
        assert_eq!(stock[2], ("Pistols".into(), chassis.into(), 2));
        assert_eq!(stock[0], ("MiscItems".into(), grip.into(), 2));
        assert_eq!(builds.len(), 3);
        assert_ne!(builds[0].key, builds[1].key);
        assert_eq!(builds[0].parts, [grip, chamber_b]);
        assert_eq!(builds[0].defining_part(), Some(chamber_b));
        assert_eq!(builds[1].parts, [chamber_a]);
        assert_eq!(builds[1].defining_part(), Some(chamber_a));
        assert_eq!(builds[2].kind, "Hound");
        assert!(builds[2].parts.is_empty());
    }

    #[test]
    fn aleca_cache_retains_the_last_valid_snapshot_after_a_truncated_write() {
        let unique = UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = env::temp_dir().join(format!("wfhelper-aleca-{}-{unique}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("lastData.dat");
        // Generated with the upstream Node cipher, with nested InventoryJson and 42 Ferrite.
        let hex = "aeef7ca2a977439230938dcbd2457be545626425b582d37fa93f7b4a5b0c428b0e4cf1394a54a89bf0798d42e803202f5dc5c2b3c926f2e0e7b0a8746c2ce2cb70095cc7409006e22211e545824172f8d3565b3ee2e049eec94877defae98aa8";
        let data: Vec<_> = (0..hex.len()).step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect();
        let mut inventory = Inventory::default();
        fs::write(&path, &data).unwrap();
        let first = inventory.refresh(&path);
        fs::write(&path, &data[..data.len() - 1]).unwrap();
        let truncated = inventory.refresh(&path);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
        assert_eq!(first, Ok(true));
        assert!(truncated.is_err());
        assert_eq!(inventory.rows, [("MiscItems".into(), "Ferrite".into(), 42)]);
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
    #[test]
    fn inventory_revision_distinguishes_source_and_size_with_the_same_timestamp() {
        let accepted = |path, size| Inventory {
            accepted: Some((PathBuf::from(path), Stamp { modified: UNIX_EPOCH, size })),
            ..Inventory::default()
        };
        let first = accepted("first.json", 10).revision().unwrap();
        assert_eq!(accepted("first.json", 10).revision().as_deref(), Some(first.as_str()));
        assert_ne!(accepted("second.json", 10).revision().as_deref(), Some(first.as_str()));
        assert_ne!(accepted("first.json", 11).revision().as_deref(), Some(first.as_str()));
        assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(Inventory::default().revision(), None);
    }
}
