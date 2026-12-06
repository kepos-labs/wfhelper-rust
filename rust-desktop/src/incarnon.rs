use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

const GENESIS_FEATURE: u64 = 512;
const MAX_EVOLUTION: u8 = 5;
const GENESIS_SUFFIX: &str = " Incarnon Genesis";
const WEAPON_COLLECTIONS: [(&str, IncarnonSlot); 3] = [
    ("LongGuns", IncarnonSlot::Primary),
    ("Pistols", IncarnonSlot::Secondary),
    ("Melee", IncarnonSlot::Melee),
];

// WFHelper 2.1.1 src/lib/world.ts. Resolve a week only with at least three live matches.
pub const CIRCUIT_ROTATION: [[&str; 5]; 9] = [
    ["Braton", "Lato", "Skana", "Paris", "Kunai"],
    ["Boar", "Gammacor", "Angstrum", "Gorgon", "Anku"],
    ["Bo", "Latron", "Furis", "Furax", "Strun"],
    ["Lex", "Magistar", "Boltor", "Bronco", "Ceramic Dagger"],
    ["Torid", "Dual Toxocyst", "Dual Ichor", "Miter", "Atomos"],
    ["Ack & Brunt", "Soma", "Vasto", "Nami Solo", "Burston"],
    ["Zylok", "Sibear", "Dread", "Despair", "Hate"],
    ["Dera", "Sybaris", "Cestra", "Sicarus", "Okina"],
    ["Vectis", "Stug", "Ballistica", "Destreza", "Obex"],
];

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum IncarnonKind {
    Genesis,
    Native,
    Unknown,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum IncarnonSlot {
    Primary,
    Secondary,
    Melee,
}

#[derive(Debug, PartialEq, Eq)]
pub struct IncarnonWeapon {
    pub name: String,
    pub item_type: Option<String>,
    pub adapter_type: Option<String>,
    pub installed_variants: Vec<String>,
    pub kind: IncarnonKind,
    pub slot: Option<IncarnonSlot>,
    pub weapon_owned: bool,
    pub ownership_known: bool,
    pub blueprint_owned: bool,
    pub adapter_count: u64,
    pub unlocked: bool,
    pub evolution: Option<u8>,
    pub circuit_weeks: Option<usize>,
}

impl IncarnonWeapon {
    fn new(name: &str, kind: IncarnonKind) -> Self {
        Self {
            name: name.into(),
            item_type: None,
            adapter_type: None,
            installed_variants: Vec::new(),
            kind,
            slot: None,
            weapon_owned: false,
            ownership_known: false,
            blueprint_owned: false,
            adapter_count: 0,
            unlocked: false,
            evolution: None,
            circuit_weeks: None,
        }
    }
}

fn name_key(name: &str) -> String {
    name.to_lowercase()
        .replace('&', " and ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn family_key(name: &str) -> String {
    let key = name_key(name);
    let base = [
        "mk1-", "prisma ", "mara ", "dex ", "telos ", "rakta ", "synoid ", "sancti ",
    ]
    .iter()
    .find_map(|prefix| key.strip_prefix(prefix))
    .unwrap_or(&key);
    [" prime", " vandal", " wraith"]
        .iter()
        .find_map(|suffix| base.strip_suffix(suffix))
        .unwrap_or(base)
        .to_owned()
}

fn item_key(id: &str, name: Option<&str>) -> String {
    name.map(family_key).unwrap_or_else(|| format!("id:{id}"))
}

fn non_empty(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.trim().is_empty())
}

fn collection<'a>(snapshot: &'a Value, key: &str) -> impl Iterator<Item = (&'a str, &'a Value)> {
    snapshot[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| Some((non_empty(&row["ItemType"])?, row)))
}

fn entry_slot(entry: &Value) -> Option<IncarnonSlot> {
    for key in ["productCategory", "category"] {
        if let Some(text) = entry[key].as_str() {
            match text.to_ascii_lowercase().as_str() {
                "longguns" | "primary" => return Some(IncarnonSlot::Primary),
                "pistols" | "secondary" => return Some(IncarnonSlot::Secondary),
                "melee" => return Some(IncarnonSlot::Melee),
                _ => {}
            }
        }
    }
    None
}

fn adapter_slot(id: &str) -> Option<IncarnonSlot> {
    let (_, part) = id.split_once("/IncarnonAdapters/")?;
    match part.split_once('/')?.0 {
        "Primary" => Some(IncarnonSlot::Primary),
        "Secondary" => Some(IncarnonSlot::Secondary),
        "Melee" => Some(IncarnonSlot::Melee),
        _ => None,
    }
}

fn leaf(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

fn seed_rotation(choices: &[&str]) -> BTreeMap<String, IncarnonWeapon> {
    let keys: BTreeSet<_> = choices.iter().map(|name| name_key(name)).collect();
    let current = CIRCUIT_ROTATION.iter().position(|week| {
        week.iter()
            .filter(|name| keys.contains(&name_key(name)))
            .count()
            >= 3
    });
    CIRCUIT_ROTATION
        .iter()
        .enumerate()
        .flat_map(|(week, names)| {
            let keys = &keys;
            names.iter().map(move |name| {
                let key = name_key(name);
                let mut row = IncarnonWeapon::new(name, IncarnonKind::Genesis);
                row.circuit_weeks = if keys.contains(&key) {
                    Some(0)
                } else {
                    current
                        .map(|now| (week + CIRCUIT_ROTATION.len() - now) % CIRCUIT_ROTATION.len())
                };
                (key, row)
            })
        })
        .collect()
}

/// Projects the WFHelper inventory without reading the game or calling an API.
///
/// The optional item catalog is WFHelper's ID-keyed item database. Without it, exact-ID
/// evidence is still shown, but aliases, adapter families, and native definitions stay unjoined.
/// Circuit estimates use the pinned rotation and disappear when the live week is ambiguous.
pub fn project(
    snapshot: &Value,
    catalog: Option<&Value>,
    hard_choices: &[&str],
) -> Vec<IncarnonWeapon> {
    let catalog = catalog.unwrap_or(&Value::Null);
    let mut rows = seed_rotation(hard_choices);
    let mut owned = BTreeMap::new();
    let mut owned_ids = BTreeMap::new();
    let mut blueprints = BTreeSet::new();
    let mut installed = BTreeMap::<_, BTreeMap<_, _>>::new();
    let mut adapters = BTreeMap::<&str, u64>::new();
    let mut observed_slots = BTreeSet::new();
    let mut resolved_slots = BTreeSet::new();

    for (column, slot) in WEAPON_COLLECTIONS {
        if snapshot[column].is_array() {
            observed_slots.insert(slot);
            resolved_slots.insert(slot);
        }
        for (id, item) in collection(snapshot, column) {
            let name = non_empty(&catalog[id]["name"]);
            if name.is_none() {
                resolved_slots.remove(&slot);
            }
            owned_ids.insert(id, slot);
            let key = item_key(id, name);
            if item["Features"].as_u64().unwrap_or(0) & GENESIS_FEATURE != 0 {
                installed.entry(key.clone()).or_default().insert(
                    id, (name.unwrap_or_else(|| leaf(id)), slot)
                );
            }
            owned.entry(key).or_insert(slot);
        }
    }
    for (id, item) in collection(snapshot, "Recipes") {
        let count = item
            .get("ItemCount")
            .map_or(1, |value| value.as_u64().unwrap_or(0));
        if let Some(product) = non_empty(&catalog[id]["buildsProduct"]).filter(|_| count > 0) {
            blueprints.insert(product);
        }
    }
    for (id, item) in collection(snapshot, "MiscItems") {
        if !id.contains("/IncarnonAdapters/") {
            continue;
        }
        let count = item["ItemCount"].as_u64().unwrap_or(0);
        if count > 0 {
            let total = adapters.entry(id).or_default();
            *total = total.saturating_add(count);
        }
    }
    if let Some(items) = catalog.as_object() {
        for (id, entry) in items {
            let Some(name) = non_empty(&entry["name"]) else {
                continue;
            };
            if let Some(base) = name.strip_suffix(GENESIS_SUFFIX) {
                let row = rows
                    .entry(name_key(base))
                    .or_insert_with(|| IncarnonWeapon::new(base, IncarnonKind::Genesis));
                if row.item_type.is_none() {
                    row.item_type = Some(id.clone());
                }
                row.adapter_type.get_or_insert_with(|| id.clone());
                row.slot = adapter_slot(id).or(row.slot);
            }
        }
        for (id, entry) in items {
            let Some(name) = non_empty(&entry["name"]) else {
                continue;
            };
            let key = name_key(name);
            if let Some(row) = rows.get_mut(&key) {
                row.item_type = Some(id.clone());
                row.slot = row.slot.or_else(|| entry_slot(entry));
            } else if entry["incarnon"] == true {
                let row = rows
                    .entry(family_key(name))
                    .or_insert_with(|| IncarnonWeapon::new(name, IncarnonKind::Native));
                if row.kind == IncarnonKind::Native && row.item_type.is_none() {
                    row.item_type = Some(id.clone());
                    row.slot = entry_slot(entry);
                }
            }
        }
    }
    for (id, count) in adapters {
        let name =
            non_empty(&catalog[id]["name"]).and_then(|name| name.strip_suffix(GENESIS_SUFFIX));
        let key = item_key(id, name);
        let row = rows.entry(key).or_insert_with(|| {
            IncarnonWeapon::new(name.unwrap_or_else(|| leaf(id)), IncarnonKind::Genesis)
        });
        row.item_type.get_or_insert_with(|| id.to_owned());
        row.adapter_type.get_or_insert_with(|| id.to_owned());
        row.slot = adapter_slot(id).or(row.slot);
        row.adapter_count = row.adapter_count.saturating_add(count);
    }
    for (key, variants) in installed {
        let (&id, &(name, slot)) = variants.first_key_value().expect("installed family has one variant");
        let row = rows
            .entry(key)
            .or_insert_with(|| IncarnonWeapon::new(name, IncarnonKind::Genesis));
        row.kind = IncarnonKind::Genesis;
        row.item_type.get_or_insert_with(|| id.to_owned());
        row.slot = row.slot.or(Some(slot));
        row.unlocked = true;
        row.installed_variants = variants.into_keys().map(str::to_owned).collect();
    }
    for (id, item) in collection(snapshot, "EvolutionProgress") {
        let Some(rank) = item["Rank"].as_f64() else {
            continue;
        };
        let tier = (rank.floor() + 1.0).clamp(1.0, f64::from(MAX_EVOLUTION)) as u8;
        let entry = &catalog[id];
        let name = non_empty(&entry["name"]);
        let slot = entry_slot(entry);
        let kind = if slot.is_some() {
            IncarnonKind::Native
        } else {
            IncarnonKind::Unknown
        };
        let row = rows
            .entry(item_key(id, name))
            .or_insert_with(|| IncarnonWeapon::new(name.unwrap_or_else(|| leaf(id)), kind));
        row.item_type.get_or_insert_with(|| id.to_owned());
        row.slot = row.slot.or(slot);
        row.evolution = row.evolution.max(Some(tier));
    }
    let mut output = Vec::with_capacity(rows.len());
    for (key, mut row) in rows {
        let owned_slot = match row.kind {
            IncarnonKind::Native => row
                .item_type
                .as_deref()
                .and_then(|id| owned_ids.get(id))
                .copied(),
            _ => owned.get(&key).copied(),
        };
        row.weapon_owned = owned_slot.is_some();
        row.slot = row.slot.or(owned_slot);
        row.ownership_known = row.weapon_owned
            || row.slot.is_some_and(|slot| match row.kind {
                IncarnonKind::Native => row.item_type.is_some() && observed_slots.contains(&slot),
                IncarnonKind::Genesis => {
                    row.item_type.is_some() && !key.starts_with("id:") && resolved_slots.contains(&slot)
                }
                IncarnonKind::Unknown => false,
            });
        if row.kind == IncarnonKind::Native {
            row.unlocked = row.weapon_owned;
            row.blueprint_owned = !row.weapon_owned
                && row
                    .item_type
                    .as_deref()
                    .is_some_and(|id| blueprints.contains(id));
        }
        output.push(row);
    }
    output.sort_by(|a, b| {
        (a.kind, a.slot.is_none(), a.slot, &a.name).cmp(&(
            b.kind,
            b.slot.is_none(),
            b.slot,
            &b.name,
        ))
    });
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn by_name<'a>(rows: &'a [IncarnonWeapon], name: &str) -> &'a IncarnonWeapon {
        rows.iter()
            .find(|row| row.name == name)
            .expect("projection row")
    }

    #[test]
    fn distinguishes_installed_variant_spare_stack_and_owned_base() {
        let catalog = json!({
            "base": {"name": "Braton", "category": "Primary"},
            "prime": {"name": "Braton Prime", "category": "Primary"},
            "vandal": {"name": "Braton Vandal", "category": "Primary"},
            "/IncarnonAdapters/Primary/BratonIncarnonUnlocker": {"name": "Braton Incarnon Genesis"},
            "/IncarnonAdapters/Primary/ToridIncarnonUnlocker": {"name": "Torid Incarnon Genesis"},
            "sidearm": {"name": "Lato", "category": "Secondary"}
        });
        let snapshot = json!({
            "LongGuns": [{"ItemType": "prime", "Features": 547}, {"ItemType": "vandal", "Features":512}, {"ItemType": "prime", "Features": 547}],
            "Pistols": [{"ItemType": "sidearm", "Features": 33}],
            "MiscItems": [
                {"ItemType": "/IncarnonAdapters/Primary/ToridIncarnonUnlocker", "ItemCount": 2},
                {"ItemType": "/IncarnonAdapters/Primary/ToridIncarnonUnlocker", "ItemCount": 3},
                {"ItemType": "/IncarnonAdapters/Primary/ToridIncarnonUnlocker"},
                {"ItemType": "/IncarnonAdapters/Primary/ToridIncarnonUnlocker", "ItemCount": -2}
            ],
            "EvolutionProgress": [
                {"ItemType": "base", "Rank": 4, "Progress": 0},
                {"ItemType": "prime", "Rank": 2, "Progress": 100}
            ]
        });
        let rows = project(&snapshot, Some(&catalog), &["Braton", "Lato", "Skana"]);
        let braton = by_name(&rows, "Braton");
        assert_eq!(braton.item_type.as_deref(), Some("base"));
        assert_eq!(braton.adapter_type.as_deref(), Some("/IncarnonAdapters/Primary/BratonIncarnonUnlocker"));
        assert_eq!(braton.installed_variants, ["prime", "vandal"]);
        assert!(braton.unlocked && braton.weapon_owned);
        assert_eq!(braton.evolution, Some(5));
        assert_eq!(braton.circuit_weeks, Some(0));
        let torid = by_name(&rows, "Torid");
        assert_eq!(torid.adapter_count, 5);
        assert!(!torid.unlocked && !torid.weapon_owned);
        let lato = by_name(&rows, "Lato");
        assert!(lato.weapon_owned && !lato.unlocked);
    }

    #[test]
    fn separates_native_blueprints_from_unlocked_weapons_and_unknown_history() {
        let catalog = json!({
            "laetum": {"name": "Laetum", "productCategory": "Pistols", "incarnon": true},
            "bp": {"name": "Laetum Blueprint", "buildsProduct": "laetum"},
            "onos": {"name": "Onos", "productCategory": "Pistols"}
        });
        let snapshot = json!({
            "Recipes": [{"ItemType": "bp", "ItemCount": 1}],
            "Pistols": [{"ItemType": "onos"}],
            "EvolutionProgress": [
                {"ItemType": "onos", "Rank": 0},
                {"ItemType": "future/Unknown", "Rank": 9},
                {"ItemType": "future/Invalid", "Rank": "4"}
            ]
        });
        let rows = project(&snapshot, Some(&catalog), &[]);
        let laetum = by_name(&rows, "Laetum");
        assert_eq!(laetum.kind, IncarnonKind::Native);
        assert!(laetum.blueprint_owned && !laetum.unlocked);
        let onos = by_name(&rows, "Onos");
        assert!(onos.weapon_owned && onos.unlocked);
        assert_eq!(onos.evolution, Some(1));
        let unknown = by_name(&rows, "Unknown");
        assert_eq!(unknown.kind, IncarnonKind::Unknown);
        assert_eq!(unknown.evolution, Some(5));
        assert!(!unknown.unlocked);
        assert!(!rows.iter().any(|row| row.name == "Invalid"));
    }

    #[test]
    fn ownership_is_proven_by_the_observed_slot_and_exact_native_id() {
        let catalog = json!({
            "/Lotus/Braton":{"name":"Braton","category":"Primary"},
            "/Lotus/Lato":{"name":"Lato","category":"Secondary"},
            "/Lotus/Laetum":{"name":"Laetum","category":"Secondary","incarnon":true},
            "/Lotus/Skana":{"name":"Skana","category":"Melee"},
            "/Lotus/FakeLaetum":{"name":"Laetum","category":"Secondary"}
        });
        let snapshot = json!({
            "LongGuns":[],
            "Pistols":[{"ItemType":"/Lotus/UnknownPistol"},{"ItemType":"/Lotus/FakeLaetum"}]
        });
        let rows = project(&snapshot, Some(&catalog), &[]);
        let braton = by_name(&rows, "Braton");
        assert!(braton.ownership_known && !braton.weapon_owned);
        assert!(!by_name(&rows, "Lato").ownership_known);
        assert!(!by_name(&rows, "Skana").ownership_known);
        let laetum = by_name(&rows, "Laetum");
        assert!(laetum.ownership_known && !laetum.weapon_owned && !laetum.unlocked);
    }

    #[test]
    fn tracks_circuit_wraparound_and_only_live_choices_when_rotation_is_unclear() {
        let rotation = project(&Value::Null, None, &["Vectis", "Stug", "Ballistica"]);
        assert_eq!(by_name(&rotation, "Obex").circuit_weeks, Some(0));
        assert_eq!(by_name(&rotation, "Braton").circuit_weeks, Some(1));
        assert_eq!(by_name(&rotation, "Dera").circuit_weeks, Some(8));

        let unclear = project(&Value::Null, None, &["Ack And Brunt"]);
        assert_eq!(by_name(&unclear, "Ack & Brunt").circuit_weeks, Some(0));
        assert_eq!(
            unclear
                .iter()
                .filter(|row| row.circuit_weeks.is_some())
                .count(),
            1
        );
    }
}
