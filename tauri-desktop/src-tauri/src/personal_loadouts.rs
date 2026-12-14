use crate::{item_catalog, refresh_inventory, Library};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use tauri::Manager;

const SLOTS: [(&str, &str); 4] = [
    ("Suits", "s"),
    ("LongGuns", "l"),
    ("Pistols", "p"),
    ("Melee", "m"),
];
const COLORS: [&str; 4] = ["pricol", "attcol", "syancol", "sigcol"];
const CHANNELS: [&str; 8] = ["t0", "t1", "t2", "t3", "m0", "m1", "en", "e1"];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoadoutSnapshot {
    loadouts: Option<Vec<Loadout>>,
    personal: Value,
    warning: Option<&'static str>,
}

#[derive(Debug, Serialize)]
struct Loadout {
    name: Option<String>,
    slots: Vec<Slot>,
}

#[derive(Debug, Serialize)]
struct Slot {
    category: &'static str,
    item: Option<Equipment>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Equipment {
    name: String,
    active_appearance: Option<usize>,
    active_mods: Option<usize>,
    hidden_when_holstered: Option<bool>,
    configs: Vec<Config>,
}

#[derive(Debug, Serialize)]
struct Config {
    name: Option<String>,
    skins: Option<Vec<EquipEntry>>,
    colors: BTreeMap<&'static str, BTreeMap<&'static str, String>>,
    upgrades: Option<Vec<EquipEntry>>,
}

#[derive(Debug, Serialize)]
struct EquipEntry {
    slot: usize,
    name: Option<String>,
    rank: Option<u64>,
}

fn text(value: &Value, limit: usize) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= limit)
}

fn instance_id(value: &Value) -> Option<&str> {
    text(&value["ItemId"]["$oid"], 512)
}

fn item_type(value: &Value) -> Option<&str> {
    text(value, 512).filter(|s| s.starts_with("/Lotus/"))
}

fn items(value: &Value, limit: usize) -> HashMap<&str, &Value> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .take(limit)
        .filter_map(|row| Some((instance_id(row)?, row)))
        .collect()
}

fn packed_color(value: &Value) -> Option<String> {
    let argb = value
        .as_i64()
        .filter(|n| (i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(n))?;
    Some(format!("#{:08x}", (argb as u32).rotate_left(8)))
}

fn rank(value: &Value) -> Option<u64> {
    let fingerprint = text(value, 16_384)?;
    serde_json::from_str::<Value>(fingerprint).ok()?["lvl"]
        .as_u64()
        .filter(|rank| *rank <= 100)
}

fn config(raw: &Value, skins: &HashMap<&str, &Value>, upgrades: &HashMap<&str, &Value>) -> Config {
    let skin_slots = raw.get("Skins").and_then(Value::as_array).map(|refs| {
        refs.iter()
            .take(128)
            .enumerate()
            .filter_map(|(slot, entry)| {
                let reference = text(entry, 512)?;
                if reference == "EmptyCustomization" || reference.ends_with("/EmptyCustomization") {
                    return None;
                }
                let kind = item_type(entry).or_else(|| {
                    skins
                        .get(reference)
                        .and_then(|row| item_type(&row["ItemType"]))
                });
                Some(EquipEntry {
                    slot,
                    name: kind.map(|kind| item_catalog::name(kind).to_owned()),
                    rank: None,
                })
            })
            .collect()
    });
    let colors = COLORS
        .into_iter()
        .filter_map(|group| {
            let channels: BTreeMap<_, _> = CHANNELS
                .into_iter()
                .filter_map(|channel| Some((channel, packed_color(&raw[group][channel])?)))
                .collect();
            (!channels.is_empty()).then_some((group, channels))
        })
        .collect();
    let upgrades = raw.get("Upgrades").and_then(Value::as_array).map(|refs| {
        refs.iter()
            .take(32)
            .enumerate()
            .filter_map(|(slot, entry)| {
                if entry.as_str() == Some("") || entry.is_null() {
                    return None;
                }
                let owned = text(entry, 512).and_then(|id| upgrades.get(id));
                let kind = owned
                    .and_then(|row| item_type(&row["ItemType"]))
                    .or_else(|| item_type(entry));
                Some(EquipEntry {
                    slot,
                    name: kind.map(|kind| item_catalog::name(kind).to_owned()),
                    rank: owned.and_then(|row| rank(&row["UpgradeFingerprint"])),
                })
            })
            .collect()
    });
    Config {
        name: text(&raw["Name"], 120).map(str::to_owned),
        skins: skin_slots,
        colors,
        upgrades,
    }
}

fn saved(inventory: &Value) -> Option<Vec<Loadout>> {
    let presets = inventory["LoadOutPresets"]["NORMAL"].as_array()?;
    let equipment = SLOTS.map(|(category, _)| items(&inventory[category], 10_000));
    let skins = items(&inventory["WeaponSkins"], 50_000);
    let mods = items(&inventory["Upgrades"], 100_000);
    Some(
        presets
            .iter()
            .take(128)
            .filter(|preset| preset.is_object())
            .map(|preset| {
                let slots = SLOTS
                    .iter()
                    .zip(&equipment)
                    .filter_map(|(&(category, key), owned)| {
                        let selection = &preset[key];
                        let instance = instance_id(selection)?;
                        let item = owned.get(instance).and_then(|raw| {
                            let kind = item_type(&raw["ItemType"])?;
                            let configs: Vec<_> = raw["Configs"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .take(12)
                                .map(|raw| config(raw, &skins, &mods))
                                .collect();
                            let index = |field: &str| {
                                selection[field]
                                    .as_u64()
                                    .and_then(|value| usize::try_from(value).ok())
                                    .filter(|&value| value < configs.len())
                            };
                            Some(Equipment {
                                name: item_catalog::name(kind).to_owned(),
                                active_appearance: index("cus"),
                                active_mods: index("mod"),
                                hidden_when_holstered: selection["hide"].as_bool(),
                                configs,
                            })
                        });
                        Some(Slot { category, item })
                    })
                    .collect();
                Loadout {
                    name: text(&preset["n"], 120).map(str::to_owned),
                    slots,
                }
            })
            .collect(),
    )
}

// Only forward display fields used by the shared Electron parser. Never expose
// the raw profile, instance identifiers or unrelated account data to the webview.
pub(crate) fn profile_fields(payload: &Value) -> Value {
    let player = &payload["Results"][0];
    let stat = |key: &str| payload["Stats"].get(key).unwrap_or(&player["Stats"][key]);
    let mut stats = serde_json::Map::new();
    for key in ["TimePlayedSec", "Income", "ReviveCount", "HealCount", "Deaths", "MeleeKills",
        "MissionsCompleted", "MissionsFailed", "MissionsQuit", "MissionsInterrupted", "MissionsDumped",
        "CiphersSolved", "CiphersFailed", "CipherTime", "PickupCount", "DestroyCount", "FishCount"] {
        if stat(key).is_number() { stats.insert(key.into(), stat(key).clone()); }
    }
    for (key, fields) in [
        ("Weapons", &["equipTime", "kills", "headshots", "assists", "xp"][..]),
        ("Enemies", &["kills", "headshots", "assists", "finishers", "deaths", "scans"]),
        ("Scans", &["scans"]), ("Abilities", &["used"]), ("Missions", &["highScore"]),
    ] {
        let Some(rows) = stat(key).as_array() else { continue };
        let filtered = rows.iter().take(10_000).filter_map(|row| {
            let id = text(&row["type"], 512)?;
            let mut entry = serde_json::json!({"type": id});
            for &field in fields {
                if row[field].is_number() { entry[field] = row[field].clone(); }
            }
            Some(entry)
        }).collect();
        stats.insert(key.into(), Value::Array(filtered));
    }
    let created = &player["Created"]["$date"];
    serde_json::json!({
        "Stats": stats,
        "Results": [{
            "DisplayName": text(&player["displayName"], 120).or_else(|| text(&player["DisplayName"], 120)),
            "PlayerLevel": player["PlayerLevel"].as_u64(),
            "Created": {"$date": created.as_u64().or_else(|| created["$numberLong"].as_str()?.parse::<u64>().ok())},
        }]
    })
}

#[tauri::command]
pub(crate) async fn personal_loadouts(app: tauri::AppHandle, seen: Option<u64>) -> Result<LoadoutSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let unreadable = refresh_inventory(&mut library).is_err();
        let snapshot = (!library.inventory_disabled && library.inventory.modified().is_some())
            .then(|| library.inventory.snapshot());
        let loadouts = snapshot.and_then(saved);
        let warning = if unreadable && snapshot.is_some() {
            Some("Dernier inventaire valide conservé.")
        } else if snapshot.is_none() {
            Some("Connecte un inventaire local pour afficher tes configurations sauvegardées.")
        } else if loadouts.is_none() {
            Some("Cet instantané ne contient pas les configurations sauvegardées.")
        } else {
            None
        };
        let personal = crate::mastery_view::codex::personal_view(&app, &library, seen);
        Ok(LoadoutSnapshot { loadouts, warning, personal })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn public_stats_keep_zero_and_precedence_without_leaking_the_raw_profile() {
        let filtered = profile_fields(&json!({
            "Results":[{"PlayerLevel":12,"AccountId":"private","Stats":{"Income":15,"MissionsCompleted":2}}],
            "Stats":{"Income":0,"Weapons":[{"type":"/Lotus/Test","xp":123,"Owner":"private"}]}
        }));
        assert_eq!(filtered["Stats"]["Income"], 0);
        assert_eq!(filtered["Stats"]["MissionsCompleted"], 2);
        assert_eq!(filtered["Stats"]["Weapons"][0]["xp"], 123);
        assert!(filtered["Stats"].get("Enemies").is_none());
        assert!(!filtered.to_string().contains("private"));
    }

    #[test]
    fn exact_instances_and_independent_configs_hide_internal_ids_and_fingerprints() {
        let data = json!({
            "LoadOutPresets": {"NORMAL": [{"n": "Fixture", "s":{"ItemId":{"$oid":"picked-instance"},"cus":0,"mod":1,"hide":true},
                "p":{"ItemId":{"$oid":"missing-instance"},"mod":0}}]},
            "Suits":[
                {"ItemId":{"$oid":"other-instance"},"ItemType":"/Lotus/Frame","Configs":[{"Name":"Other"}]},
                {"ItemId":{"$oid":"picked-instance"},"ItemType":"/Lotus/Frame","Configs":[
                    {"Name":"Appearance","Skins":["owned-skin","missing-skin"],"pricol":{"t0":4279312947u64}},
                    {"Name":"Build","Upgrades":["ranked-mod","","unresolved-mod","/Lotus/DirectMod"]}
                ]}],
            "Upgrades":[{"ItemId":{"$oid":"ranked-mod"},"ItemType":"/Lotus/Mod","UpgradeFingerprint":"{\"lvl\":7,\"private\":\"not-for-ui\"}"}],
            "WeaponSkins":[{"ItemId":{"$oid":"owned-skin"},"ItemType":"/Lotus/Skin"}]
        });
        let saved = serde_json::to_value(saved(&data)).unwrap();
        let frame = &saved[0]["slots"][0]["item"];
        assert_eq!(frame["activeAppearance"], 0);
        assert_eq!(frame["activeMods"], 1);
        assert_eq!(frame["hiddenWhenHolstered"], true);
        assert_eq!(frame["configs"][0]["name"], "Appearance");
        assert_eq!(frame["configs"][0]["skins"][0]["name"], "Skin");
        assert!(frame["configs"][0]["skins"][1]["name"].is_null());
        assert_eq!(frame["configs"][0]["colors"]["pricol"]["t0"], "#112233ff");
        assert!(frame["configs"][0]["upgrades"].is_null());
        assert_eq!(frame["configs"][1]["upgrades"][0]["rank"], 7);
        assert_eq!(frame["configs"][1]["upgrades"][1]["slot"], 2);
        assert!(frame["configs"][1]["upgrades"][1]["name"].is_null());
        assert_eq!(frame["configs"][1]["upgrades"][2]["name"], "DirectMod");
        assert!(saved[0]["slots"][1]["item"].is_null());
        let serialized = saved.to_string();
        for secret in [
            "picked-instance",
            "missing-instance",
            "ranked-mod",
            "owned-skin",
            "not-for-ui",
        ] {
            assert!(!serialized.contains(secret));
        }
    }

    #[test]
    fn absence_is_distinct_from_an_empty_preset_list_or_config() {
        assert!(saved(&json!({"LoadOutPreset":{"n":"Public"}})).is_none());
        assert!(saved(&json!({"LoadOutPresets":{"NORMAL":[]}}))
            .unwrap()
            .is_empty());
        let result = saved(&json!({
            "LoadOutPresets":{"NORMAL":[{"s":{"ItemId":{"$oid":"exact"},"cus":88,"mod":-1}}]},
            "Suits":[{"ItemId":{"$oid":"exact"},"ItemType":"/Lotus/Frame","Configs":[{"Skins":[],"Upgrades":[]}]}]
        })).unwrap();
        let item = result[0].slots[0].item.as_ref().unwrap();
        assert_eq!(item.active_appearance, None);
        assert_eq!(item.active_mods, None);
        assert!(item.configs[0].skins.as_ref().unwrap().is_empty());
        assert!(item.configs[0].upgrades.as_ref().unwrap().is_empty());
    }
}
