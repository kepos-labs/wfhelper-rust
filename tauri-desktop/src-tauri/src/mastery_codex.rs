use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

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
                    wiki_page: info["link"].as_str().filter(|link| !link.is_empty()).map(str::to_owned),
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
