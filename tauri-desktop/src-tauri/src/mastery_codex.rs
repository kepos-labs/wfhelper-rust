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
    let rows = profile
        .pointer("/Stats/Scans")
        .filter(|row| !row.is_null())
        .or_else(|| profile.pointer("/Results/0/Stats/Scans"))
        .and_then(Value::as_array)
        .filter(|rows| rows.len() <= 10_000)
        .ok_or("Cet export doit contenir Stats.Scans avec au plus 10 000 entrées.")?;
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
        let Some(count) = row["scans"]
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
    Ok(json!({"scans": scans.into_iter().collect::<Vec<_>>()}))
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
