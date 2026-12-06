use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

static CODEX: LazyLock<BTreeMap<String, Option<Enemy>>> = LazyLock::new(|| {
    let data: Value =
        serde_json::from_str(include_str!("../../../src/data/codexScanRequirements.json"))
            .expect("catalogue Codex enregistré dans le dépôt");
    index(&data)
});

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Enemy {
    name: String,
    faction: Option<String>,
    scans: Option<u64>,
    class: Option<String>,
    description: Option<String>,
    link: String,
    base_level: Option<u64>,
    planets: Vec<String>,
    tiles: Vec<String>,
    missions: Vec<String>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn list(value: &Value, key: &str) -> Vec<String> {
    value[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row.as_str())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .collect()
}

fn index(data: &Value) -> BTreeMap<String, Option<Enemy>> {
    let mut entries = BTreeMap::new();
    for (source, prefer) in [("requirements", true), ("extraInfo", false)] {
        let mut current = BTreeMap::new();
        for row in data[source]
            .as_object()
            .into_iter()
            .flat_map(|rows| rows.values())
        {
            let Some(name) = text(row, "name") else {
                continue;
            };
            let key = name.to_lowercase();
            let faction = text(row, "faction");
            if faction
                .as_deref()
                .is_some_and(|group| matches!(group, "lore" | "objects"))
            {
                continue;
            }
            let entry = Enemy {
                link: text(row, "link").unwrap_or_else(|| name.clone()),
                name,
                faction,
                scans: row["scans"].as_u64(),
                class: text(row, "type"),
                description: text(row, "description"),
                base_level: row["baseLevel"].as_u64(),
                planets: list(row, "planets"),
                tiles: list(row, "tileSets"),
                missions: list(row, "missions"),
            };
            current
                .entry(key)
                .and_modify(|previous| *previous = None)
                .or_insert(Some(entry));
        }
        for (key, entry) in current {
            if prefer {
                entries.insert(key, entry);
            } else {
                entries.entry(key).or_insert(entry);
            }
        }
    }
    entries
}

pub(super) fn enemy(name: &str) -> Option<&'static Enemy> {
    CODEX.get(&name.trim().to_lowercase())?.as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prefers_detailed_codex_entries_and_avoids_ambiguous_names() {
        let catalog = index(&json!({
            "requirements":{
                "first":{"name":"Lancer","planets":["Earth"],"scans":20},
                "second":{"name":"Butcher"},
                "third":{"name":"Butcher"}
            },
            "extraInfo":{
                "fourth":{"name":"Lancer","scans":5},
                "fifth":{"name":"Butcher","scans":5},
                "sixth":{"name":"Terminal","faction":"objects"}
            }
        }));
        assert_eq!(catalog["lancer"].as_ref().unwrap().scans, Some(20));
        assert_eq!(catalog["lancer"].as_ref().unwrap().planets, ["Earth"]);
        assert!(catalog["butcher"].is_none());
        assert!(!catalog.contains_key("terminal"));
        assert!(enemy("Lancer").is_some());
    }
}
