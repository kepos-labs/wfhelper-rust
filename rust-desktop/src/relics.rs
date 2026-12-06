#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_uses_any_obtainable_refinement_and_preserves_unknown_flags() {
        let bronze = "/Lotus/Types/Game/Projections/T1VoidProjectionABronze";
        let silver = "/Lotus/Types/Game/Projections/T1VoidProjectionASilver";
        let catalogue = |source: Value| {
            Catalog::parse(&serde_json::json!([
                {"uniqueName":bronze,"name":"Lith X1 Intact","vaulted":true,
                 "rewards":[{"chance":2,"item":{"name":"Fixture Part"}}]},
                {"uniqueName":silver,"name":"Lith X1 Exceptional","vaulted":source["vaulted"],
                 "dropCount":source["dropCount"],"drops":source["drops"],
                 "rewards":[{"chance":4,"item":{"name":"Fixture Part"}}]}
            ])).unwrap()
        };
        let rows = [("MiscItems".into(), bronze.into(), 1)];
        for (input, expected) in [
            (serde_json::json!({"vaulted":true,"dropCount":3}), Some(false)),
            (serde_json::json!({"vaulted":true,"drops":[{}]}), Some(false)),
            (serde_json::json!({"vaulted":true,"dropCount":0,"drops":[{}]}), Some(true)),
            (serde_json::json!({"vaulted":true,"drops":[]}), Some(true)),
            (serde_json::json!({"drops":[]}), None),
        ] {
            let catalog = catalogue(input);
            assert_eq!(groups(&rows, Some(&catalog))[0].vaulted(&catalog), expected);
        }
    }

    #[test]
    fn groups_eterna_as_requiem_without_assigning_a_refinement() {
        let id = "/Lotus/Types/Game/Projections/T5VoidProjectionImmortalOmniA";
        let catalog = Catalog::parse(&serde_json::json!([
            {"uniqueName":id,"name":"Requiem Eterna Relic","vaulted":true,
             "drops":[{"location":"Kuva Flood"}],
             "rewards":[{"chance":9.5,"item":{"name":"Lohk"}}]}
        ])).unwrap();
        let rows = [("MiscItems".into(), id.into(), 1)];
        let groups = groups(&rows, Some(&catalog));
        assert_eq!(groups[0].era, "Requiem");
        assert_eq!(groups[0].counts, [0; 4]);
        assert_eq!(
            groups[0].other.as_ref().map(|(id, count)| (id.as_str(), *count)),
            Some((id, 1))
        );
        assert_eq!(groups[0].vaulted(&catalog), Some(false));
    }

    #[test]
    fn corrects_reward_rarity_using_the_refinements_probability_bands() {
        let value = serde_json::json!([
            {"uniqueName":"/Lotus/ProjectionSilver","name":"Lith X1 Exceptional","rewards":[
                {"chance":23.33,"rarity":"Uncommon","item":{"name":"Common part"}},
                {"chance":13,"rarity":"Common","item":{"name":"Uncommon part"}},
                {"chance":4,"rarity":"Common","item":{"name":"Rare part"}},
                {"chance":42,"rarity":"Special","item":{"name":"Special part"}}
            ]},
            {"uniqueName":"/Lotus/ProjectionPlatinum","name":"Lith X1 Radiant","rewards":[
                {"chance":20,"rarity":"Common","item":{"name":"Uncommon part"}}
            ]}
        ]);
        let catalog = Catalog::parse(&value).unwrap();
        let rarities = |id| {
            catalog.get(id).unwrap().rewards.iter()
                .map(|reward| reward.rarity.as_deref())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            rarities("/Lotus/ProjectionSilver"),
            [Some("Common"), Some("Uncommon"), Some("Rare"), Some("Special")]
        );
        assert_eq!(rarities("/Lotus/ProjectionPlatinum"), [Some("Uncommon")]);
    }

    #[test]
    fn groups_vanguard_stock_without_merging_it_into_axi() {
        let intact = "/Lotus/Types/Game/Projections/T4VanguardVaultABronze";
        let radiant = "/Lotus/Types/Game/Projections/T4VanguardVaultAPlatinum";
        let unrelated = "/Lotus/Other/T4VanguardVaultABronze";
        let rows = [
            ("LevelKeys".into(), intact.into(), 5),
            ("MiscItems".into(), intact.into(), 7),
            ("MiscItems".into(), radiant.into(), 1),
            ("MiscItems".into(), unrelated.into(), 9),
        ];
        let groups = groups(&rows, None);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].era, "Vanguard");
        assert_eq!(groups[0].counts, [7, 0, 0, 1]);
        assert_eq!(groups[0].variants[3].as_deref(), Some(radiant));
    }

    #[test]
    fn combines_mirrors_without_merging_refinements() {
        let intact = "/Lotus/Types/Game/Projections/T1VoidProjectionHydroidPrimeBBronze";
        let radiant = "/Lotus/Types/Game/Projections/T1VoidProjectionHydroidPrimeBPlatinum";
        let rows = [
            ("LevelKeys".into(), intact.into(), 5),
            ("MiscItems".into(), intact.into(), 7),
            ("MiscItems".into(), radiant.into(), 1),
            ("MiscItems".into(), "/Lotus/Other/Ferrite".into(), 99),
        ];
        let relics = owned(&rows);
        assert_eq!(relics.len(), 2);
        assert_eq!(relics[0], (intact, 7));
        assert_eq!(relics[1], (radiant, 1));
        assert_eq!(variant(intact), ("Lith", "Intacte"));
        assert_eq!(variant(radiant), ("Lith", "Éclatante"));
    }

    #[test]
    fn keeps_reward_odds_distinct_for_exact_refinements_and_rejects_bad_rows() {
        let value = serde_json::json!({"relics":[
            {"uniqueName":"/Lotus/ProjectionBronze","name":"Lith X1 Intact","vaulted":true,
             "rewards":[{"chance":2,"rarity":"Rare","item":{"name":"Fixture Prime"}}]},
            {"uniqueName":"/Lotus/ProjectionPlatinum","name":"Lith X1 Radiant","vaulted":true,
             "rewards":[{"chance":10,"rarity":"Rare","item":{"name":"Fixture Prime"}}]},
            {"uniqueName":"/Lotus/Bad","name":"Bad","rewards":[
             {"chance":101,"item":{"name":"Fixture Prime"}}]}
        ]});
        let catalog = Catalog::parse(&value).unwrap();
        assert_eq!(catalog.len(), 2);
        assert_eq!(
            catalog.get("/Lotus/ProjectionBronze").unwrap().rewards[0].chance,
            2.0
        );
        assert_eq!(
            catalog.get("/Lotus/ProjectionPlatinum").unwrap().rewards[0].chance,
            10.0
        );
        assert!(catalog.get("/Lotus/Bad").is_none());
    }

    #[test]
    fn groups_stock_by_projection_family_even_when_display_names_collide() {
        let owned_id = "/Lotus/Types/Game/Projections/T1VoidProjectionDBronze";
        let radiant_id = "/Lotus/Types/Game/Projections/T1VoidProjectionDPlatinum";
        let collision = "/Lotus/Types/Game/Projections/T1VoidProjectionEBronze";
        let value = serde_json::json!([
            {"uniqueName":owned_id,"name":"Lith G12 Intact","rewards":[{"chance":2,"item":{"name":"Part D"}}]},
            {"uniqueName":radiant_id,"name":"Lith G12 Radiant","rewards":[{"chance":10,"item":{"name":"Part D"}}]},
            {"uniqueName":collision,"name":"Lith G12 Intact","rewards":[{"chance":2,"item":{"name":"Part E"}}]}
        ]);
        let catalog = Catalog::parse(&value).unwrap();
        let rows = [
            ("LevelKeys".into(), owned_id.into(), 5),
            ("MiscItems".into(), owned_id.into(), 7),
            ("LevelKeys".into(), collision.into(), 2),
        ];
        let groups = groups(&rows, Some(&catalog));
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].counts, [7, 0, 0, 0]);
        assert_eq!(groups[0].variants[3].as_deref(), Some(radiant_id));
        assert!(groups[0].matches("part d", Some(&catalog)));
        assert!(!groups[1].matches("part d", Some(&catalog)));
        assert!((shared_chance(10.0, 4) - 34.39).abs() < 1e-10);
    }
}
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Reward {
    pub name: String,
    pub item_id: Option<String>,
    pub chance: f64,
    pub rarity: Option<String>,
    pub image: Option<String>,
    pub ducats: Option<u64>,
}

pub struct Entry {
    pub name: String,
    pub vaulted: Option<bool>,
    pub rewards: Vec<Reward>,
}

#[derive(Default)]
pub struct Catalog {
    entries: BTreeMap<String, Entry>,
}

pub const ERAS: [&str; 8] = [
    "Toutes les ères",
    "Lith",
    "Meso",
    "Neo",
    "Axi",
    "Requiem",
    "Omnia",
    "Vanguard",
];
pub const QUALITY_LABELS: [&str; 4] = ["Intacte", "Exceptionnelle", "Impeccable", "Éclatante"];
const QUALITY_SUFFIXES: [&str; 4] = [" Intact", " Exceptional", " Flawless", " Radiant"];
const RARITY_CHANCES: [[f64; 3]; 4] = [
    [25.33, 11.0, 2.0],
    [23.33, 13.0, 4.0],
    [20.0, 17.0, 6.0],
    [16.67, 20.0, 10.0],
];
const ID_SUFFIXES: [[&str; 2]; 4] = [
    ["Bronze", "Intact"],
    ["Silver", "Exceptional"],
    ["Gold", "Flawless"],
    ["Platinum", "Radiant"],
];

pub struct Group {
    pub name: String,
    pub era: &'static str,
    pub variants: [Option<String>; 4],
    pub counts: [u64; 4],
    pub other: Option<(String, u64)>,
}

impl Group {
    pub fn vaulted(&self, catalog: &Catalog) -> Option<bool> {
        let mut all_vaulted = None;
        let mut unknown = false;
        for id in self
            .variants
            .iter()
            .flatten()
            .chain(self.other.iter().map(|(id, _)| id))
        {
            match catalog.get(id).and_then(|entry| entry.vaulted) {
                Some(false) => return Some(false),
                Some(true) => all_vaulted = Some(true),
                None => unknown = true,
            }
        }
        if unknown { None } else { all_vaulted }
    }

    pub fn matches(&self, query: &str, catalog: Option<&Catalog>) -> bool {
        self.name.to_lowercase().contains(query)
            || self.era.to_lowercase().contains(query)
            || self
                .variants
                .iter()
                .flatten()
                .chain(self.other.iter().map(|(id, _)| id))
                .any(|id| {
                    id.to_lowercase().contains(query)
                        || catalog
                            .and_then(|catalog| catalog.get(id))
                            .is_some_and(|entry| {
                                entry
                                    .rewards
                                    .iter()
                                    .any(|reward| reward.name.to_lowercase().contains(query))
                            })
                })
    }
}

fn group_name(entry: &Entry, quality: usize) -> Option<&str> {
    entry
        .name
        .strip_suffix(QUALITY_SUFFIXES[quality])
        .filter(|name| !name.is_empty())
}

fn projection_family(id: &str, quality: usize) -> &str {
    ID_SUFFIXES[quality]
        .iter()
        .find_map(|suffix| id.strip_suffix(suffix))
        .unwrap_or(id)
}

pub fn groups(rows: &[(String, String, u64)], catalog: Option<&Catalog>) -> Vec<Group> {
    let mut groups = BTreeMap::<(&str, &str, &str), Group>::new();
    for (id, count) in owned(rows) {
        let (era, quality) = variant(id);
        let slot = QUALITY_LABELS.iter().position(|label| *label == quality);
        let entry = catalog.and_then(|catalog| catalog.get(id));
        let name = slot.and_then(|slot| group_name(entry?, slot));
        let label = name
            .or_else(|| entry.map(|entry| entry.name.as_str()))
            .unwrap_or_else(|| id.rsplit('/').next().unwrap_or(id));
        let discriminator = slot.map_or(id, |slot| projection_family(id, slot));
        let label = if entry.is_none() {
            discriminator.rsplit('/').next().unwrap_or(discriminator)
        } else {
            label
        };
        let group = groups
            .entry((era, label, discriminator))
            .or_insert_with(|| Group {
                name: label.into(),
                era,
                variants: Default::default(),
                counts: [0; 4],
                other: None,
            });
        if let Some(slot) = slot {
            group.variants[slot] = Some(id.into());
            group.counts[slot] = group.counts[slot].saturating_add(count);
        } else {
            group.other = Some((id.into(), count));
        }
    }
    if let Some(catalog) = catalog {
        for (id, entry) in &catalog.entries {
            let (era, quality) = variant(id);
            let Some(slot) = QUALITY_LABELS.iter().position(|label| *label == quality) else {
                continue;
            };
            let Some(name) = group_name(entry, slot) else {
                continue;
            };
            if let Some(group) = groups.get_mut(&(era, name, projection_family(id, slot))) {
                group.variants[slot].get_or_insert_with(|| id.clone());
            }
        }
    }
    groups.into_values().collect()
}

/// Chance of seeing the reward at least once with independent rolls of the same refinement.
pub fn shared_chance(chance: f64, players: u8) -> f64 {
    100.0 * (1.0 - (1.0 - chance / 100.0).powi(i32::from(players)))
}

impl Catalog {
    pub fn parse(value: &Value) -> Result<Self, String> {
        let rows = value
            .as_array()
            .or_else(|| value["relics"].as_array())
            .ok_or("Catalogue de reliques WFCD invalide")?;
        if rows.len() > 10_000 {
            return Err("Catalogue de reliques trop volumineux".into());
        }
        let mut entries = BTreeMap::new();
        for row in rows {
            let Some(id) = row["uniqueName"]
                .as_str()
                .filter(|id| id.starts_with("/Lotus/"))
            else {
                continue;
            };
            let Some(name) = row["name"].as_str().filter(|name| !name.trim().is_empty()) else {
                continue;
            };
            let refinement = QUALITY_SUFFIXES.iter().position(|suffix| name.ends_with(suffix));
            let Some(raw) = row["rewards"]
                .as_array()
                .filter(|raw| !raw.is_empty() && raw.len() <= 16)
            else {
                continue;
            };
            let rewards: Option<Vec<_>> = raw
                .iter()
                .map(|reward| {
                    let name = reward["item"]["name"].as_str()?.trim();
                    let chance = reward["chance"]
                        .as_f64()
                        .filter(|chance| (0.0..=100.0).contains(chance))?;
                    if name.is_empty() {
                        return None;
                    }
                    // The source rarity can reflect a drop-rate band instead of the relic tier.
                    let rarity = refinement
                        .and_then(|index| {
                            RARITY_CHANCES[index]
                                .iter()
                                .position(|expected| (chance - expected).abs() < 0.5)
                        })
                        .map(|index| ["Common", "Uncommon", "Rare"][index])
                        .or_else(|| reward["rarity"].as_str())
                        .map(str::to_owned);
                    Some(Reward {
                        name: name.into(),
                        item_id: reward["item"]["uniqueName"].as_str().map(str::to_owned),
                        chance,
                        rarity,
                        image: reward["item"]["imageName"].as_str().map(str::to_owned),
                        ducats: reward["item"]["ducats"].as_u64(),
                    })
                })
                .collect();
            if let Some(rewards) = rewards {
                // A listed drop source takes precedence over a stale vaulted flag.
                let has_drops = row["dropCount"].as_u64().map_or_else(
                    || row["drops"].as_array().is_some_and(|drops| !drops.is_empty()),
                    |count| count > 0,
                );
                let vaulted = if has_drops {
                    Some(false)
                } else {
                    row["vaulted"].as_bool()
                };
                if entries
                    .insert(
                        id.into(),
                        Entry {
                            name: name.into(),
                            vaulted,
                            rewards,
                        },
                    )
                    .is_some()
                {
                    return Err("Identifiant de relique en double dans le catalogue".into());
                }
            }
        }
        if entries.is_empty() {
            return Err("Le catalogue ne contient aucune table de récompenses valide".into());
        }
        Ok(Self { entries })
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.get(id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn all(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }
}

pub fn owned(rows: &[(String, String, u64)]) -> Vec<(&str, u64)> {
    let mut counts = BTreeMap::<&str, u64>::new();
    for (category, id, quantity) in rows {
        if matches!(category.as_str(), "LevelKeys" | "MiscItems" | "Recipes")
            && (id.contains("VoidProjection")
                || id.starts_with("/Lotus/Relics/")
                || id.starts_with("/Lotus/Types/Game/Projections/T4VanguardVault"))
        {
            let count = counts.entry(id).or_default();
            *count = (*count).max(*quantity);
        }
    }
    counts.into_iter().filter(|(_, count)| *count > 0).collect()
}

pub fn variant(id: &str) -> (&'static str, &'static str) {
    let name = id.rsplit('/').next().unwrap_or(id);
    let era = [
        ("T1VoidProjection", "Lith"),
        ("Lith", "Lith"),
        ("T2VoidProjection", "Meso"),
        ("Meso", "Meso"),
        ("T3VoidProjection", "Neo"),
        ("Neo", "Neo"),
        ("T4VoidProjection", "Axi"),
        ("Axi", "Axi"),
        ("T5VoidProjectionImmortal", "Requiem"),
        ("Requiem", "Requiem"),
        ("Omnia", "Omnia"),
        ("T4VanguardVault", "Vanguard"),
        ("Vanguard", "Vanguard"),
    ]
    .into_iter()
    .find_map(|(prefix, era)| {
        (name != "T5VoidProjectionImmortalOmni" && name.starts_with(prefix)).then_some(era)
    })
    .unwrap_or("Ère inconnue");
    let refinement = [
        ("Bronze", "Intacte"),
        ("Intact", "Intacte"),
        ("Silver", "Exceptionnelle"),
        ("Exceptional", "Exceptionnelle"),
        ("Gold", "Impeccable"),
        ("Flawless", "Impeccable"),
        ("Platinum", "Éclatante"),
        ("Radiant", "Éclatante"),
    ]
    .into_iter()
    .find_map(|(suffix, quality)| name.ends_with(suffix).then_some(quality))
    .unwrap_or("Raffinement inconnu");
    (era, refinement)
}
