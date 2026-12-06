use crate::item_catalog;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    time::UNIX_EPOCH,
};

pub(super) const HISTORY_LIMIT: u64 = 8 * 1024 * 1024;
const OWNERSHIP_KEYS: &[&str] = &[
    "Suits",
    "LongGuns",
    "Pistols",
    "Melee",
    "Sentinels",
    "SentinelWeapons",
    "SpaceSuits",
    "SpaceGuns",
    "SpaceMelee",
    "OperatorAmps",
    "MechSuits",
    "RawUpgrades",
    "Upgrades",
    "LevelKeys",
    "MiscItems",
    "FlavourItems",
    "Arcanes",
];
const DUCATS: &str = "/Lotus/Types/Items/MiscItems/PrimeBucks";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Offer {
    pub id: String,
    pub name: String,
    pub ducats: Option<u64>,
    pub credits: Option<u64>,
    pub last_seen: Option<i64>,
    pub owned: Option<bool>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Visit {
    id: String,
    activation: i64,
    expiry: i64,
    location: String,
    offers: Vec<Offer>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct History {
    pub rows: Vec<Offer>,
    visits: Vec<Visit>,
    pub(super) updated: i64,
    coverage_start: Option<i64>,
}

#[derive(Serialize)]
pub(super) struct Stock {
    pub available: bool,
    ids: BTreeSet<String>,
    credits: Option<u64>,
    ducats: Option<u64>,
}

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn id(value: &Value) -> Option<String> {
    let path = value.as_str()?;
    if path.len() > 512 || !path.starts_with("/Lotus/") || path.chars().any(char::is_control) {
        return None;
    }
    Some(match path.strip_prefix("/Lotus/StoreItems/") {
        Some(path) => format!("/Lotus/{path}"),
        None => path.to_owned(),
    })
}

fn timestamp(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .filter(|value| (1..=8_640_000_000_000_000).contains(value))
}

fn named(value: &Value, id: &str) -> String {
    let known = item_catalog::name(id);
    if known != id.rsplit('/').next().unwrap_or(id) {
        return known.to_owned();
    }
    value["item"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(known)
        .to_owned()
}

pub(super) fn live(value: &Value) -> Vec<Offer> {
    let mut keyed = BTreeMap::new();
    for (index, row) in rows(value).enumerate() {
        let canonical = id(&row["uniqueName"]);
        let Some(name) = canonical.as_deref().map(|id| named(row, id)).or_else(|| {
            row["item"]
                .as_str()
                .filter(|name| !name.trim().is_empty())
                .map(str::to_owned)
        }) else {
            continue;
        };
        let id = canonical.unwrap_or_else(|| format!("unidentified:{index}"));
        keyed.entry(id.clone()).or_insert_with(|| Offer {
            id,
            name,
            ducats: row["ducats"].as_u64(),
            credits: row["credits"].as_u64(),
            last_seen: None,
            owned: None,
        });
    }
    keyed.into_values().collect()
}

pub(super) fn history(value: &Value) -> Result<History, String> {
    let data = &value["data"];
    if value["ok"].as_bool() != Some(true) || data["version"].as_u64() != Some(1) {
        return Err("Historique Baro non reconnu.".into());
    }
    let updated = timestamp(&data["updatedAt"]).ok_or("Date de l’historique Baro invalide.")?;
    let entries = data["lastSeen"]
        .as_array()
        .filter(|rows| rows.len() <= 5000)
        .ok_or("Historique des offres Baro invalide.")?;
    let raw_visits = data["visits"]
        .as_array()
        .filter(|rows| rows.len() <= 128)
        .ok_or("Historique des visites Baro invalide.")?;
    let mut offers = BTreeMap::<String, Offer>::new();
    for row in entries {
        let Some(id) = id(&row["uniqueName"]) else {
            continue;
        };
        let Some(last_seen) = timestamp(&row["lastSeen"]) else {
            continue;
        };
        if offers
            .get(&id)
            .and_then(|row| row.last_seen)
            .is_some_and(|known| known >= last_seen)
        {
            continue;
        }
        offers.insert(
            id.clone(),
            Offer {
                name: named(row, &id),
                id,
                ducats: row["ducats"].as_u64(),
                credits: row["credits"].as_u64(),
                last_seen: Some(last_seen),
                owned: None,
            },
        );
    }
    let mut visits = Vec::new();
    let mut visit_ids = BTreeSet::new();
    for row in raw_visits {
        let invalid = "Visite Baro invalide dans l’historique.";
        let visit_id = row["id"]
            .as_str()
            .filter(|value| {
                (1..=64).contains(&value.len())
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
            .ok_or(invalid)?;
        let activation = timestamp(&row["activation"]).ok_or(invalid)?;
        let expiry = timestamp(&row["expiry"])
            .filter(|end| *end > activation)
            .ok_or(invalid)?;
        let location = row["node"]
            .as_str()
            .filter(|value| value.len() <= 128)
            .ok_or(invalid)?;
        let items = row["items"]
            .as_array()
            .filter(|items| items.len() <= 500)
            .ok_or(invalid)?;
        if !visit_ids.insert(visit_id) {
            return Err(invalid.into());
        }
        let mut item_ids = BTreeSet::new();
        let mut visit_offers = Vec::new();
        for item in items {
            let id = id(&item["uniqueName"]).ok_or(invalid)?;
            let cost = |key| match item.get(key) {
                Some(Value::Null) => Ok(None),
                Some(value) => value
                    .as_u64()
                    .filter(|price| *price <= 9_007_199_254_740_991)
                    .map(Some)
                    .ok_or(invalid),
                None => Err(invalid),
            };
            if !item_ids.insert(id.clone()) {
                return Err(invalid.into());
            }
            visit_offers.push(Offer {
                name: named(item, &id),
                id,
                ducats: cost("ducats")?,
                credits: cost("credits")?,
                last_seen: None,
                owned: None,
            });
        }
        visits.push(Visit {
            id: visit_id.into(),
            activation,
            expiry,
            location: location.into(),
            offers: visit_offers,
        });
    }
    visits.sort_unstable_by_key(|row| std::cmp::Reverse(row.activation));
    Ok(History {
        rows: offers.into_values().collect(),
        visits,
        updated,
        coverage_start: timestamp(&data["coverageStart"]),
    })
}

pub(super) fn read_history(path: &Path) -> Result<Option<History>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(HISTORY_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    parse_bytes(&bytes).map(Some)
}

fn parse_bytes(bytes: &[u8]) -> Result<History, String> {
    if bytes.len() as u64 > HISTORY_LIMIT {
        return Err("Historique Baro trop volumineux.".into());
    }
    let value = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    history(&value)
}

pub(super) fn updated_history(
    path: Option<&Path>,
    bytes: &[u8],
    last_update: Option<i64>,
) -> Result<(History, Option<String>), String> {
    let history = parse_bytes(bytes)?;
    if last_update.is_some_and(|updated| history.updated < updated) {
        return Err("Le flux Baro est antérieur à l’historique conservé.".into());
    }
    let warning = path
        .ok_or("Dossier d’historique Baro indisponible.".into())
        .and_then(|path| write_history(path, bytes))
        .err()
        .map(|error| format!("Historique conservé pour cette session · {error}"));
    Ok((history, warning))
}

fn write_history(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or("Dossier d’historique Baro indisponible.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let unique = UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
    let staging = parent.join(format!(".baro-{}-{unique}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staging)
        .map_err(|error| error.to_string())?;
    let write = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(error) = write.and_then(|_| fs::rename(&staging, path)) {
        let _ = fs::remove_file(staging);
        return Err(error.to_string());
    }
    Ok(())
}

pub(super) fn stock(value: Option<&Value>) -> Stock {
    let snapshot = value.unwrap_or(&Value::Null);
    // Older WFHelper snapshots store arcanes among upgrades. An absent
    // dedicated Arcanes slice therefore does not imply a partial export.
    let available = OWNERSHIP_KEYS
        .iter()
        .filter(|&&key| key != "Arcanes")
        .all(|key| snapshot[*key].is_array());
    let ids = OWNERSHIP_KEYS
        .iter()
        .flat_map(|key| rows(&snapshot[key]))
        .filter_map(|row| {
            let positive = row
                .get("ItemCount")
                .or_else(|| row.get("Count"))
                .is_none_or(|value| value.as_u64().is_some_and(|count| count > 0));
            positive.then(|| id(&row["ItemType"])).flatten()
        })
        .collect();
    let credits = snapshot["RegularCredits"].as_u64();
    let ducats = snapshot["MiscItems"].as_array().and_then(|rows| {
        rows.iter()
            .find(|row| row["ItemType"].as_str() == Some(DUCATS))
            .map_or(Some(0), |row| row["ItemCount"].as_u64())
    });
    Stock {
        available,
        ids,
        credits,
        ducats,
    }
}

impl Stock {
    pub(super) fn owns(&self, id: &str) -> Option<bool> {
        if self.ids.contains(id) {
            return Some(true);
        }
        self.available.then_some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn public_cache_reloads_visit_prices_and_keeps_newer_data_after_bad_refreshes() {
        let unique = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir =
            std::env::temp_dir().join(format!("wfhelper-baro-{}-{unique}", std::process::id()));
        let path = dir.join("baro-history.json");
        let document = json!({"ok":true,"data":{"version":1,"updatedAt":50,"lastSeen":[
            {"uniqueName":"/Lotus/Test","lastSeen":30,"ducats":100}
        ],"visits":[
            {"id":"early","activation":10,"expiry":20,"node":"Earth","items":[
                {"uniqueName":"/Lotus/StoreItems/Test","ducats":80,"credits":null}
            ]},
            {"id":"later","activation":30,"expiry":40,"node":"Mars","items":[
                {"uniqueName":"/Lotus/Test","ducats":100,"credits":700}
            ]}
        ]}});
        let bytes = serde_json::to_vec(&document).unwrap();
        let (first, warning) = updated_history(Some(&path), &bytes, None).unwrap();
        assert!(warning.is_none());
        assert_eq!(first.visits[0].offers[0].ducats, Some(100));
        assert_eq!(first.visits[1].offers[0].ducats, Some(80));
        assert_eq!(first.visits[1].offers[0].credits, None);
        assert_eq!(first.visits[1].offers[0].id, first.rows[0].id);
        assert!(updated_history(Some(&path), b"{", Some(first.updated)).is_err());
        let mut bad = document.clone();
        bad["data"]["visits"][0]["items"] = json!(null);
        assert!(updated_history(
            Some(&path),
            &serde_json::to_vec(&bad).unwrap(),
            Some(first.updated)
        )
        .is_err());
        let mut old = document;
        old["data"]["updatedAt"] = json!(45);
        assert!(updated_history(
            Some(&path),
            &serde_json::to_vec(&old).unwrap(),
            Some(first.updated)
        )
        .is_err());
        let loaded = read_history(&path).unwrap().unwrap();
        assert_eq!(loaded.visits.len(), 2);
        assert_eq!(loaded.visits[1].offers[0].ducats, Some(80));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn canonical_ids_join_current_history_and_partial_stock_without_false_negatives() {
        let history = history(
            &json!({"ok":true,"data":{"version":1,"updatedAt":20,"visits":[],"lastSeen":[
                {"uniqueName":"/Lotus/Test","lastSeen":10,"credits":60},
                {"uniqueName":"/Lotus/StoreItems/Test","lastSeen":15,"ducats":30}
            ]}}),
        )
        .unwrap();
        let live = live(
            &json!([{"uniqueName":"/Lotus/StoreItems/Test","item":"Test Offer","credits":90}]),
        );
        let stock = stock(Some(
            &json!({"FlavourItems":[{"ItemType":"/Lotus/StoreItems/Test", "Count":1}],
            "MiscItems":[{"ItemType":DUCATS,"ItemCount":2}]}),
        ));
        assert_eq!(history.rows.len(), 1);
        assert_eq!(history.rows[0].last_seen, Some(15));
        assert_eq!(live[0].id, history.rows[0].id);
        assert_eq!(live[0].credits, Some(90));
        assert_eq!(live[0].ducats, None);
        assert_eq!(stock.owns(&live[0].id), Some(true));
        assert_eq!(stock.owns("/Lotus/Unknown"), None);
        assert_eq!(stock.ducats, Some(2));
    }
}
