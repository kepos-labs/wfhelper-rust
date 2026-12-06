use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};
use wfhelper_rust::drops::SearchMode;

static CODEX: LazyLock<BTreeMap<String, Option<Enemy>>> = LazyLock::new(|| {
    let data: Value =
        serde_json::from_str(include_str!("../../../src/data/codexScanRequirements.json"))
            .expect("catalogue Codex enregistré dans le dépôt");
    index(&data)
});

static SPAWNS: LazyLock<Spawns> = LazyLock::new(|| {
    serde_json::from_str(include_str!("wiki-spawns.json")).expect("catalogue des apparitions")
});

#[derive(Deserialize)]
struct Spawns {
    nodes: Vec<SpawnNode>,
    enemies: BTreeMap<String, Vec<usize>>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SpawnNode {
    id: String,
    node: String,
    planet: String,
    mission: String,
    min_level: u16,
    max_level: u16,
    dark_sector: bool,
}

pub(super) fn spawn_nodes(name: &str, mode: SearchMode) -> Vec<&'static SpawnNode> {
    if !matches!(mode, SearchMode::Place | SearchMode::Enemy) || enemy(name).is_none() {
        return Vec::new();
    }
    SPAWNS
        .enemies
        .get(&name.trim().to_lowercase())
        .into_iter()
        .flatten()
        .filter_map(|&index| SPAWNS.nodes.get(index))
        .collect()
}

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
    fn spawn_lookup_scopes_exact_enemy_identity_and_search_mode() {
        let rows = spawn_nodes("  Swarm Mutalist Moa  ", SearchMode::Place);
        assert!(rows.len() > 12);
        for (id, name, mission) in [
            ("SolNode162", "Isos", "Capture"),
            ("SolNode153", "Brugia", "Sauvetage"),
        ] {
            let row = rows.iter().find(|row| row.id == id).unwrap();
            assert_eq!(
                (row.planet.as_str(), row.node.as_str(), row.mission.as_str()),
                ("Éris", name, mission)
            );
            assert_eq!(
                (row.min_level, row.max_level, row.dark_sector),
                (32, 36, false)
            );
        }
        let enemy_mode = spawn_nodes("Swarm Mutalist MOA", SearchMode::Enemy);
        assert_eq!(
            rows.iter().map(|row| &row.id).collect::<Vec<_>>(),
            enemy_mode.iter().map(|row| &row.id).collect::<Vec<_>>()
        );
        assert!(spawn_nodes("Swarm Mutalist MOA", SearchMode::Item).is_empty());
        assert!(spawn_nodes("Brugia", SearchMode::Place).is_empty());
        assert!(spawn_nodes("Mutalist MOA", SearchMode::Place).is_empty());
        assert!(spawn_nodes("Deimos Swarm Mutalist MOA", SearchMode::Enemy)
            .iter()
            .all(|row| row.id != "SolNode162" && row.id != "SolNode153"));
    }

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
