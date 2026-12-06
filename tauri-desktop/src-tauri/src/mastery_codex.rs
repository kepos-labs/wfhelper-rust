use crate::history_view::follow;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
};

static PROFILE: Mutex<follow::Follow> = Mutex::new(follow::Follow::new());

fn parse_profile(content: &str) -> Result<Value, String> {
    let profile: Value = serde_json::from_str(content.trim_start_matches('\u{feff}'))
        .map_err(|_| "Cet export ne contient pas de JSON lisible.")?;
    let profile_rows = profile
        .pointer("/Stats/Scans")
        .filter(|row| !row.is_null())
        .or_else(|| profile.pointer("/Results/0/Stats/Scans"));
    let (rows, count_key, fetched_at) = if let Some(rows) = profile_rows {
        (rows, "scans", None)
    } else {
        let account_valid = profile["accountId"].as_str().is_some_and(|id| {
            id.len() == 24 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        });
        if !account_valid {
            return Err("Choisis un export Stats.Scans ou le fichier codex-scans.json de WFHelper.".into());
        }
        let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_millis();
        let timestamp = profile["fetchedAt"].as_u64()
            .filter(|value| *value > 0 && u128::from(*value) <= now)
            .ok_or("La date de synchronisation du cache Codex est invalide.")?;
        (&profile["scans"], "count", Some(timestamp))
    };
    let rows = rows.as_array().filter(|rows| rows.len() <= 10_000)
        .ok_or("Cet export doit contenir une liste de 10 000 scans maximum.")?;
    let mut scans = BTreeMap::<&str, u64>::new();
    for row in rows {
        let Some(id) = row["type"].as_str().filter(|id| {
            id.len() <= 512
                && id.strip_prefix("/Lotus/").is_some_and(|tail| {
                    !tail.is_empty()
                        && tail.bytes().all(|byte| {
                            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'/' | b'-')
                        })
                })
        }) else {
            continue;
        };
        let Some(count) = row[count_key]
            .as_u64()
            .filter(|count| *count <= 9_007_199_254_740_991)
        else {
            continue;
        };
        let previous = scans.entry(id).or_default();
        *previous = (*previous).max(count);
    }
    if scans.is_empty() && !rows.is_empty() {
        return Err("Aucun relevé de scan valide dans cet export.".into());
    }
    let mut result = json!({"scans": scans.into_iter().collect::<Vec<_>>()});
    if let Some(timestamp) = fetched_at {
        result["source"] = json!("wfhelper-cache");
        result["fetched_at"] = json!(timestamp);
    }
    Ok(result)
}

#[tauri::command]
pub(crate) async fn choose_codex_profile(
    window: tauri::WebviewWindow,
) -> Result<Option<Value>, String> {
    follow::choose(
        window,
        &PROFILE,
        "Choisir l’export JSON des scans du Codex",
        parse_profile,
    )
    .await
}

#[tauri::command]
pub(crate) async fn poll_codex_profile(seen: Option<u32>) -> Result<Option<Value>, String> {
    follow::poll(&PROFILE, seen, parse_profile).await
}

#[tauri::command]
pub(crate) fn stop_codex_profile() -> Result<(), String> {
    follow::stop(&PROFILE)
}

static CATALOG: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/data/codexScanRequirements.json"))
        .expect("catalogue Codex enregistré dans le dépôt")
});

#[derive(Serialize)]
pub(super) struct Codex {
    rows: Vec<Entry>,
    reported: usize,
}

#[derive(Serialize)]
struct Entry {
    id: String,
    name: String,
    faction: Option<String>,
    required: Option<u64>,
    scans: Option<u64>,
    planets: Vec<String>,
    wiki_page: Option<String>,
}

pub(super) fn project(snapshot: Option<&Value>) -> Codex {
    build(&CATALOG, snapshot)
}

#[derive(Serialize)]
pub(super) struct Detail<'a> {
    id: String,
    class: Option<&'a str>,
    description: Option<&'a str>,
    base_level: Option<u64>,
    tiles: Vec<&'a str>,
    missions: Vec<&'a str>,
    wiki_page: Option<&'a str>,
}

pub(super) fn entry_detail(id: &str) -> Option<Detail<'static>> {
    detail(&CATALOG, id)
}

fn detail<'a>(catalog: &'a Value, id: &str) -> Option<Detail<'a>> {
    let entry = catalog["requirements"].get(id).or_else(|| catalog["extraInfo"].get(id))?;
    let text = |key| entry[key].as_str().map(str::trim).filter(|text| !text.is_empty());
    let strings = |key| entry[key].as_array().into_iter().flatten().filter_map(Value::as_str)
        .map(str::trim).filter(|text| !text.is_empty()).collect();
    Some(Detail {
        id: id.into(),
        class: text("type"),
        description: text("description"),
        base_level: entry["baseLevel"].as_u64().filter(|level| *level > 0),
        tiles: strings("tileSets"),
        missions: strings("missions"),
        wiki_page: text("link"),
    })
}

fn build(catalog: &Value, snapshot: Option<&Value>) -> Codex {
    let mut counts = BTreeMap::<&str, u64>::new();
    for row in snapshot
        .and_then(|data| data["LoreFragmentScans"].as_array())
        .into_iter()
        .flatten()
    {
        let Some(id) = row["ItemType"]
            .as_str()
            .filter(|id| id.starts_with("/Lotus/") && id.len() <= 512)
        else {
            continue;
        };
        let Some(count) = row["Progress"]
            .as_u64()
            .filter(|count| *count <= 9_007_199_254_740_991)
        else {
            continue;
        };
        let previous = counts.entry(id).or_default();
        *previous = (*previous).max(count);
    }
    let mut entries = BTreeMap::new();
    for section in ["extraInfo", "requirements"] {
        for (id, info) in catalog[section].as_object().into_iter().flatten() {
            let Some(name) = info["name"].as_str().filter(|name| !name.trim().is_empty()) else {
                continue;
            };
            let faction = info["faction"].as_str();
            let scans = (faction == Some("lore"))
                .then(|| {
                    counts
                        .get(id.as_str())
                        .into_iter()
                        .chain(counts.get(format!("{id}Deco").as_str()))
                        .max()
                        .copied()
                })
                .flatten();
            entries.insert(
                id,
                Entry {
                    id: id.clone(),
                    name: name.into(),
                    faction: faction.map(str::to_owned),
                    required: info["scans"].as_u64().filter(|required| *required > 0),
                    scans,
                    planets: info["planets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|row| row.as_str().map(str::to_owned))
                        .collect(),
                    wiki_page: info["link"]
                        .as_str()
                        .filter(|link| !link.is_empty())
                        .map(str::to_owned),
                },
            );
        }
    }
    let rows: Vec<_> = entries.into_values().collect();
    let reported = rows.iter().filter(|row| row.scans.is_some()).count();
    Codex { rows, reported }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn imports_the_upstream_scan_cache_with_its_real_timestamp_and_no_account_id() {
        let cached = json!({
            "accountId":"0123456789abcdef01234567","fetchedAt":1710000000123_i64,
            "scans":[{"type":"/Lotus/TestAvatar","count":9},{"type":"/Lotus/ZeroAvatar","count":0}]
        });
        let parsed = parse_profile(&cached.to_string()).unwrap();
        assert_eq!(parsed["scans"], json!([["/Lotus/TestAvatar",9],["/Lotus/ZeroAvatar",0]]));
        assert_eq!(parsed["fetched_at"], 1710000000123_i64);
        assert_eq!(parsed["source"], "wfhelper-cache");
        assert!(!parsed.to_string().contains("0123456789abcdef"));
        let unrelated = r#"{"scans":[],"fetchedAt":10}"#;
        assert!(parse_profile(unrelated).is_err());
        assert!(parse_profile(r#"{"accountId":"0123456789abcdef01234567","scans":[],"fetchedAt":99999999999999}"#).is_err());
    }

    #[test]
    fn detail_uses_exact_codex_id_for_same_name_variants() {
        let data = json!({
            "requirements":{
                "/Lotus/Enemy/A":{"name":"Crewman","baseLevel":5,"type":"Ranged","description":"A description","tileSets":["Ship"],"missions":["Defense"]},
                "/Lotus/Enemy/B":{"name":"Crewman","baseLevel":20,"link":"Crewman Eximus"}
            }
        });
        let first = detail(&data, "/Lotus/Enemy/A").unwrap();
        let second = detail(&data, "/Lotus/Enemy/B").unwrap();
        assert_eq!(first.base_level, Some(5));
        assert_eq!(first.class, Some("Ranged"));
        assert_eq!(first.description, Some("A description"));
        assert_eq!(first.tiles, ["Ship"]);
        assert_eq!(first.missions, ["Defense"]);
        assert_eq!(second.base_level, Some(20));
        assert_eq!(second.wiki_page, Some("Crewman Eximus"));
        assert!(detail(&data, "Crewman").is_none());
    }

    #[test]
    fn followed_profile_preserves_last_good_scans_during_rewrites_without_leaking_other_fields() {
        let profile = |count| {
            json!({"Results":[{"Stats":{"Scans":[
            {"type":"/Lotus/TestAvatar","scans":count},{"type":"/Lotus/TestAvatar","scans":1},
            {"type":"/Lotus/Invalid","scans":"70"},{"type":"https://outside.test","scans":8}
        ]}}],"unused":{"private":"must not project"}})
        };
        let (initial, change) = (profile(3), profile(24));
        let path = std::env::temp_dir().join(format!(
            "wfhelper-codex-{}-{}.json",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, initial.to_string()).unwrap();
        let mut source =
            crate::history_view::follow::Source::open(path.clone(), 1, parse_profile).unwrap();
        let first = source.report(None, None);
        assert_eq!(
            first["snapshot"]["scans"],
            json!([["/Lotus/TestAvatar", 3]])
        );
        assert!(!first.to_string().contains("must not project"));
        std::fs::write(&path, "{").unwrap();
        assert!(source.refresh(parse_profile).is_err());
        assert_eq!(source.snapshot["scans"], first["snapshot"]["scans"]);
        std::fs::write(&path, change.to_string()).unwrap();
        assert!(source.refresh(parse_profile).unwrap());
        assert_eq!(source.snapshot["scans"], json!([["/Lotus/TestAvatar", 24]]));
        std::fs::remove_file(path).unwrap();
        assert_eq!(
            parse_profile(r#"{"Stats":{"Scans":[]}}"#).unwrap(),
            json!({"scans":[]})
        );
        assert!(parse_profile(r#"{"Stats":{"Scans":[{"type":"bad","scans":0}]}}"#).is_err());
    }

    #[test]
    fn fragments_use_local_counts_and_enemies_keep_unknown_progress() {
        let catalogue = json!({"extraInfo":{
            "/Lotus/Fragment":{"name":"Fragment","faction":"lore","scans":5},
            "/Lotus/Unknown":{"name":"Other fragment","faction":"lore","scans":5}
        },"requirements":{"/Lotus/Enemy":{"name":"Enemy","faction":"grineer","scans":20}}});
        let snapshot = json!({"LoreFragmentScans":[
            {"ItemType":"/Lotus/FragmentDeco","Progress":3},
            {"ItemType":"/Lotus/FragmentDeco","Progress":2},
            {"ItemType":"/Lotus/Enemy","Progress":20},
            {"ItemType":"/Lotus/Unknown","Progress":"0"}
        ]});
        let data = build(&catalogue, Some(&snapshot));
        assert_eq!(data.reported, 1);
        assert_eq!(data.rows[0].scans, None);
        assert_eq!(data.rows[1].scans, Some(3));
        assert_eq!(data.rows[2].scans, None);
        assert!(project(None).rows.len() > 1000);
    }
}
