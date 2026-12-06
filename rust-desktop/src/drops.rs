use serde_json::Value;
use std::collections::BTreeSet;

const ENEMY_SOURCES: &[(&str, &str, &str)] = &[
    ("enemyModTables", "enemyName", "mods"),
    ("enemyBlueprintTables", "enemyName", "items"),
    ("resourceByAvatar", "source", "items"),
    ("sigilByAvatar", "source", "items"),
    ("additionalItemByAvatar", "source", "items"),
];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum DropKind {
    Mission,
    Enemy,
    Relic,
    Bounty,
    Sortie,
    Quest,
    Syndicate,
    Dojo,
}

#[derive(Clone, Debug)]
pub struct DropRow {
    pub item: String,
    pub place: String,
    pub kind: DropKind,
    pub rarity: Option<String>,
    /// Percentage points, so 0.75 represents a drop chance of 0.75%.
    pub chance: Option<f64>,
    pub standing: Option<u64>,
    pub rotation: Option<String>,
    pub stage: Option<String>,
    pub game_mode: Option<String>,
}

#[derive(Default, Debug)]
pub struct DropTable {
    pub rows: Vec<DropRow>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchMode {
    Item,
    Place,
    Enemy,
}

#[derive(Default, Debug)]
pub struct SearchResult<'a> {
    pub rows: Vec<&'a DropRow>,
    pub total: usize,
}

impl DropTable {
    pub fn detail(&self, query: &str, mode: SearchMode) -> SearchResult<'_> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return SearchResult::default();
        }
        let mut rows: Vec<_> = self
            .rows
            .iter()
            .filter(|row| match mode {
                SearchMode::Item => item_base(&row.item).to_lowercase() == query,
                SearchMode::Place => base_location(row).to_lowercase() == query,
                SearchMode::Enemy => {
                    row.kind == DropKind::Enemy && row.place.to_lowercase() == query
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            b.chance
                .unwrap_or(-1.0)
                .total_cmp(&a.chance.unwrap_or(-1.0))
                .then_with(|| a.item.cmp(&b.item))
                .then_with(|| a.place.cmp(&b.place))
        });
        SearchResult {
            total: rows.len(),
            rows,
        }
    }

    pub fn search(&self, query: &str, mode: SearchMode, limit: usize) -> SearchResult<'_> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return SearchResult::default();
        }
        let mut matches: Vec<_> = self
            .rows
            .iter()
            .filter_map(|row| {
                if mode == SearchMode::Enemy && row.kind != DropKind::Enemy {
                    return None;
                }
                let field = if mode == SearchMode::Item {
                    &row.item
                } else {
                    &row.place
                };
                let mut field = field.to_lowercase();
                if mode == SearchMode::Place && row.kind == DropKind::Dojo {
                    field.push_str(" dojo");
                }
                let position = field.find(&query)?;
                let score = if position == 0 {
                    0
                } else if field[..position].ends_with(char::is_whitespace) {
                    1
                } else {
                    2
                };
                Some((score, row))
            })
            .collect();
        matches.sort_unstable_by(|(score_a, a), (score_b, b)| {
            score_a
                .cmp(score_b)
                .then_with(|| b.chance.unwrap_or(0.0).total_cmp(&a.chance.unwrap_or(0.0)))
                .then_with(|| a.item.cmp(&b.item))
                .then_with(|| a.place.cmp(&b.place))
        });
        let total = matches.len();
        let rows = matches
            .into_iter()
            .take(limit)
            .map(|(_, row)| row)
            .collect();
        SearchResult { rows, total }
    }
}

pub fn item_base(item: &str) -> &str {
    let Some((count, name)) = item.split_once(' ') else {
        return item;
    };
    if let Some(number) = count.strip_suffix(['x', 'X', '×']) {
        if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) {
            return name.trim_start();
        }
    }
    item
}

pub fn base_location(row: &DropRow) -> &str {
    let mut place = row.place.as_str();
    if let Some(stage) = row.stage.as_deref() {
        place = place
            .strip_suffix(')')
            .and_then(|value| value.strip_suffix(stage))
            .and_then(|value| value.strip_suffix(" ("))
            .unwrap_or(place);
    }
    if let Some(rotation) = row.rotation.as_deref() {
        place = place
            .strip_suffix(rotation)
            .and_then(|value| value.strip_suffix(", Rotation "))
            .unwrap_or(place);
    }
    place
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn name(reward: &Value) -> Option<&str> {
    ["itemName", "item", "modName"]
        .into_iter()
        .find_map(|key| text(reward, key))
}

fn chance(value: &Value) -> Option<f64> {
    let number = value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse::<f64>().ok())?;
    (0.0..=100.0).contains(&number).then_some(number + 0.0)
}

fn reward_rows(
    rows: &mut Vec<DropRow>,
    list: &Value,
    place: &str,
    kind: DropKind,
    mode: Option<&str>,
    rotation: Option<&str>,
) {
    let Some(list) = list.as_array() else { return };
    for reward in list {
        let Some(item) = name(reward) else { continue };
        let rotation = text(reward, "rotation").or(rotation);
        let stage = text(reward, "stage");
        let mut location = place.to_owned();
        if let Some(rotation) = rotation {
            location.push_str(", Rotation ");
            location.push_str(rotation);
        }
        if let Some(stage) = stage {
            location.push_str(" (");
            location.push_str(stage);
            location.push(')');
        }
        rows.push(DropRow {
            item: item.to_owned(),
            place: location,
            kind,
            rarity: text(reward, "rarity").map(str::to_owned),
            chance: chance(&reward["chance"]),
            standing: None,
            rotation: rotation.map(str::to_owned),
            stage: stage.map(str::to_owned),
            game_mode: mode.map(str::to_owned),
        });
    }
}

fn mission_rewards(rows: &mut Vec<DropRow>, rewards: &Value, place: &str, mode: Option<&str>) {
    reward_container(rows, rewards, place, DropKind::Mission, mode);
}

fn reward_container(
    rows: &mut Vec<DropRow>,
    rewards: &Value,
    place: &str,
    kind: DropKind,
    mode: Option<&str>,
) {
    if let Some(rotations) = rewards.as_object() {
        for (rotation, list) in rotations {
            reward_rows(rows, list, place, kind, mode, Some(rotation));
        }
    } else {
        reward_rows(rows, rewards, place, kind, mode, None);
    }
}

fn table<'a>(value: &'a Value, key: &str) -> Result<Option<&'a [Value]>, String> {
    value
        .get(key)
        .map(|entries| {
            entries
                .as_array()
                .map(Vec::as_slice)
                .ok_or_else(|| format!("{key} doit être une liste"))
        })
        .transpose()
}

/// Flatten the acquisition tables from WFCD's public all.json.
pub fn parse(value: &Value) -> Result<DropTable, String> {
    let mut rows = Vec::new();
    let mut recognized = false;
    if let Some(missions) = value.get("missionRewards") {
        recognized = true;
        for (planet, nodes) in missions
            .as_object()
            .ok_or("missionRewards doit être un objet")?
        {
            let Some(nodes) = nodes.as_object() else {
                continue;
            };
            for (node, info) in nodes {
                mission_rewards(
                    &mut rows,
                    &info["rewards"],
                    &format!("{node} ({planet})"),
                    text(info, "gameMode"),
                );
            }
        }
    }
    if let Some(transient) = table(value, "transientRewards")? {
        recognized = true;
        for entry in transient {
            let place = text(entry, "objectiveName").unwrap_or("Mission");
            mission_rewards(&mut rows, &entry["rewards"], place, text(entry, "gameMode"));
        }
    }
    for (key, name_key) in [
        ("modLocations", "modName"),
        ("blueprintLocations", "itemName"),
    ] {
        if let Some(locations) = table(value, key)? {
            recognized = true;
            for entry in locations {
                let Some(item) = text(entry, name_key) else {
                    continue;
                };
                let Some(enemies) = entry["enemies"].as_array() else {
                    continue;
                };
                for enemy in enemies {
                    if let Some(place) = text(enemy, "enemyName") {
                        rows.push(DropRow {
                            item: item.to_owned(),
                            place: place.to_owned(),
                            kind: DropKind::Enemy,
                            rarity: text(enemy, "rarity").map(str::to_owned),
                            chance: chance(&enemy["chance"]),
                            standing: None,
                            rotation: None,
                            stage: None,
                            game_mode: None,
                        });
                    }
                }
            }
        }
    }
    for &(key, place_key, reward_key) in ENEMY_SOURCES {
        if let Some(sources) = table(value, key)? {
            recognized = true;
            for entry in sources {
                if let Some(place) = text(entry, place_key) {
                    reward_rows(
                        &mut rows,
                        &entry[reward_key],
                        place,
                        DropKind::Enemy,
                        None,
                        None,
                    );
                }
            }
        }
    }
    recognized |= supplementary(value, &mut rows)?;
    if !recognized {
        return Err("Aucune table d’acquisition WFCD reconnue".into());
    }
    let mut seen = BTreeSet::new();
    rows.retain(|row| {
        seen.insert((
            row.kind,
            row.item.clone(),
            row.place.clone(),
            row.rarity.clone(),
            row.chance.map(f64::to_bits),
            row.standing,
        ))
    });
    Ok(DropTable { rows })
}

fn supplementary(value: &Value, rows: &mut Vec<DropRow>) -> Result<bool, String> {
    const ROTATING: &[(&str, &str, DropKind)] = &[
        ("keyRewards", "keyName", DropKind::Quest),
        ("cetusBountyRewards", "bountyLevel", DropKind::Bounty),
        ("solarisBountyRewards", "bountyLevel", DropKind::Bounty),
        ("deimosRewards", "bountyLevel", DropKind::Bounty),
        ("zarimanRewards", "bountyLevel", DropKind::Bounty),
        ("entratiLabRewards", "bountyLevel", DropKind::Bounty),
        ("hexRewards", "bountyLevel", DropKind::Bounty),
    ];
    let mut recognized = false;
    for &(key, place_key, kind) in ROTATING {
        if let Some(entries) = table(value, key)? {
            recognized = true;
            for entry in entries {
                if let Some(place) = text(entry, place_key) {
                    reward_container(rows, &entry["rewards"], place, kind, None);
                }
            }
        }
    }
    if let Some(entries) = table(value, "relics")? {
        recognized = true;
        for entry in entries {
            if text(entry, "state").is_some_and(|state| !state.eq_ignore_ascii_case("intact")) {
                continue;
            }
            let (Some(tier), Some(relic)) = (text(entry, "tier"), text(entry, "relicName")) else {
                continue;
            };
            let first = rows.len();
            reward_container(
                rows,
                &entry["rewards"],
                &format!("{tier} {relic} Relic"),
                DropKind::Relic,
                None,
            );
            for row in &mut rows[first..] {
                if let Some((_, rarity)) = row.chance.and_then(|chance| {
                    [(25.33_f64, "Common"), (11.0, "Uncommon"), (2.0, "Rare")]
                        .into_iter()
                        .find(|&(expected, _)| (chance - expected).abs() < 0.5)
                }) {
                    row.rarity = Some(rarity.into());
                }
            }
        }
    }
    if table(value, "sortieRewards")?.is_some() {
        recognized = true;
        reward_rows(
            rows,
            &value["sortieRewards"],
            "Sortie",
            DropKind::Sortie,
            None,
            None,
        );
    }
    if let Some(entries) = value.get("syndicates") {
        recognized = true;
        let entries = entries.as_object().ok_or("syndicates doit être un objet")?;
        for (syndicate, list) in entries {
            for entry in list.as_array().into_iter().flatten() {
                let place = text(entry, "place").unwrap_or(syndicate);
                let Some(item) = name(entry) else { continue };
                rows.push(DropRow {
                    item: item.into(),
                    place: place.into(),
                    kind: DropKind::Syndicate,
                    rarity: None,
                    chance: None,
                    standing: entry["standing"].as_u64(),
                    rotation: None,
                    stage: None,
                    game_mode: None,
                });
            }
        }
    }
    Ok(recognized)
}

/// Deterministic sources absent from the random drop tables.
pub fn add_bundled_sources(table: &mut DropTable) -> Result<(), String> {
    let dojo: Value = serde_json::from_str(include_str!("../../src/data/dojoResearch.json"))
        .map_err(|error| error.to_string())?;
    let entries = dojo["entries"]
        .as_array()
        .ok_or("Catalogue du dojo invalide")?;
    let mut seen: BTreeSet<_> = table
        .rows
        .iter()
        .map(|row| (row.item.clone(), row.place.clone()))
        .collect();
    for entry in entries {
        let (Some(item), Some(place)) = (text(entry, "item"), text(entry, "lab")) else {
            continue;
        };
        if seen.insert((item.to_owned(), place.to_owned())) {
            table.rows.push(DropRow {
                item: item.into(),
                place: place.into(),
                kind: DropKind::Dojo,
                rarity: None,
                chance: None,
                standing: None,
                rotation: None,
                stage: None,
                game_mode: None,
            });
        }
    }
    let item = "Helminth Archon Shard Segment Blueprint";
    let place = "Veilbreaker";
    if !seen.contains(&(item.into(), place.into())) {
        table.rows.push(DropRow {
            item: item.into(),
            place: place.into(),
            kind: DropKind::Quest,
            rarity: None,
            chance: None,
            standing: None,
            rotation: None,
            stage: None,
            game_mode: None,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn drilldown_keeps_variants_and_rotations_while_avoiding_fuzzy_matches() {
        let table = parse(&json!({
            "missionRewards": {"Earth":{"Coba":{"rewards":{"A":[{"item":"2X Endo","chance":25.0}],
                "B":[{"item":"Endo","chance":12.5,"stage":"First"}]}},
                "Coba Prime":{"rewards":[{"item":"Endo Sculpture"}]}}},
            "enemyModTables":[{"enemyName":"Coba","mods":[{"modName":"Endo"}]},
                {"enemyName":"Coba Eximus","mods":[{"modName":"Endo"}]}]
        }))
        .unwrap();
        assert_eq!(table.detail("Endo", SearchMode::Item).total, 4);
        assert_eq!(table.detail("Coba (Earth)", SearchMode::Place).total, 2);
        assert_eq!(table.detail("Coba", SearchMode::Enemy).total, 1);
        assert_eq!(item_base("2X Endo"), "Endo");
    }

    #[test]
    fn rotations_and_stages_do_not_collapse_distinct_mission_drops() {
        let table = parse(&json!({"missionRewards": {
            "Mercury": {"Apollodorus": {"gameMode": "Survival", "rewards": {
                "A": [{"itemName": "Vitus Essence", "chance": "7", "rarity": "Rare"}],
                "C": [{"item": "Vitus Essence", "chance": 9.5, "rotation": "C", "stage": "Stage 3"}]
            }}},
            "Earth": {"Lua": {"rewards": [{"itemName": "Vitus Essence", "rotation": "B"}]}}
        }}))
        .unwrap();
        let results = table.search("vitus", SearchMode::Item, 2);
        assert_eq!(results.total, 3);
        let row = results.rows[0];
        assert_eq!(row.place, "Apollodorus (Mercury), Rotation C (Stage 3)");
        assert_eq!(row.rotation.as_deref(), Some("C"));
        assert_eq!(row.stage.as_deref(), Some("Stage 3"));
        assert_eq!(row.game_mode.as_deref(), Some("Survival"));
        assert_eq!(row.chance, Some(9.5));
        assert_eq!(results.rows[1].chance, Some(7.0));
        assert_eq!(
            table.search("Lua", SearchMode::Place, 10).rows[0].chance,
            None
        );
        assert_eq!(table.search("Lua", SearchMode::Enemy, 10).total, 0);
    }

    #[test]
    fn enemy_mirrors_deduplicate_and_enemy_search_ranks_exact_prefix_first() {
        let table = parse(&json!({
            "modLocations": [{"modName":"Serration","enemies":[
                {"enemyName":"Grineer Lancer","chance":11.06,"rarity":"Common"}
            ]}],
            "enemyModTables": [
                {"enemyName":"Grineer Lancer","mods":[{"modName":"Serration","chance":11.06,"rarity":"Common"}]},
                {"enemyName":"Lancer Eximus","mods":[{"modName":"Vitality","chance":1}]}
            ],
            "resourceByAvatar": [{"source":"Grineer Lancer","items":[{"item":"Ferrite","chance":0}]}],
            "transientRewards": [{"objectiveName":"Lancer Dive","rewards":[{"item":"Endo","chance":100}]}]
        })).unwrap();
        assert_eq!(table.rows.len(), 4);
        let hits = table.search("lancer", SearchMode::Enemy, 5);
        assert_eq!(hits.total, 3);
        assert_eq!(hits.rows[0].place, "Lancer Eximus");
        assert_eq!(hits.rows[1].item, "Serration");
        assert_eq!(hits.rows[2].chance, Some(0.0));
        assert_eq!(table.search("lancer", SearchMode::Place, 1).total, 4);
        assert_eq!(table.search("   ", SearchMode::Place, 10).total, 0);
    }

    #[test]
    fn validates_table_shape_and_keeps_bad_rate_unknown() {
        assert!(parse(&json!({"other":[]})).is_err());
        assert!(parse(&json!({"enemyModTables":{}})).is_err());
        let table = parse(&json!({"enemyBlueprintTables": [{
            "enemyName":"Enemy","items":[{
                "itemName":"Test Blueprint", "chance":"101"
            }]
        }]}))
        .unwrap();
        assert_eq!(table.rows[0].chance, None);
    }

    #[test]
    fn keeps_intact_relic_sources_and_non_random_bundled_acquisitions() {
        let mut table = parse(&json!({
            "relics": [
                {"tier":"Axi","relicName":"A1","state":"Intact","rewards":[
                    {"item":"Nikana Prime Blueprint","chance":25.33,"rarity":"Uncommon"}
                ]},
                {"tier":"Axi","relicName":"A1","state":"Radiant","rewards":[
                    {"item":"Nikana Prime Blueprint","chance":16.67,"rarity":"Rare"}
                ]}
            ],
            "solarisBountyRewards": [
                {"bountyLevel":"Orb Vallis","rewards":{"A":[{"item":"Endo","stage":"Stage 2","chance":20}]}}
            ],
            "syndicates": {"Example":[{"item":"Offering"}]}
        })).unwrap();
        add_bundled_sources(&mut table).unwrap();
        let count = table.rows.len();
        add_bundled_sources(&mut table).unwrap();
        assert_eq!(table.rows.len(), count);
        let relics = table.search("Nikana Prime Blueprint", SearchMode::Item, 10);
        assert_eq!(relics.total, 1);
        assert_eq!(relics.rows[0].rarity.as_deref(), Some("Common"));
        assert!(table.search("Orb Vallis", SearchMode::Place, 10).rows[0].kind == DropKind::Bounty);
        assert!(table.search("dojo", SearchMode::Place, 10).total > 0);
        let veilbreaker = table.search("Veilbreaker", SearchMode::Place, 10);
        assert_eq!(veilbreaker.rows[0].chance, None);
    }
}
