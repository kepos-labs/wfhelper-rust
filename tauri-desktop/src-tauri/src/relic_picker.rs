#[cfg(test)]
use serde_json::Value;
#[cfg(any(windows, test))]
use std::collections::HashSet;
use std::collections::{BTreeMap, BTreeSet};
#[cfg(windows)]
use std::sync::Mutex;
#[cfg(windows)]
use tauri::Manager;
#[cfg(any(windows, test))]
use wfhelper_rust::relics;
#[cfg(any(windows, test))]
use wfhelper_rust::relics::Reward;

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PickerFilters {
    query: String,
    vault: String,
    refinement: Option<u8>,
    #[serde(default)]
    use_owned_refinement: bool,
    #[serde(default)]
    pinned: BTreeMap<String, u8>,
    #[serde(default)]
    owned_above: u8,
    reward_stock: Option<RewardStock>,
    rarity: Option<String>,
    needed_reward_keys: Option<BTreeSet<String>>,
    sort: String,
    direction: i8,
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
enum RewardStock {
    Held,
    Missing,
}

impl Default for PickerFilters {
    fn default() -> Self {
        Self {
            query: String::new(),
            vault: "any".into(),
            refinement: None,
            use_owned_refinement: false,
            pinned: BTreeMap::new(),
            owned_above: 0,
            reward_stock: None,
            rarity: None,
            needed_reward_keys: None,
            sort: "platinum".into(),
            direction: -1,
        }
    }
}

impl PickerFilters {
    pub(crate) fn valid(&self) -> bool {
        self.query.chars().count() <= 200
            && !self.query.chars().any(char::is_control)
            && matches!(self.vault.as_str(), "any" | "vaulted" | "open" | "unknown")
            && self.refinement.is_none_or(|value| value <= 3)
            && matches!(self.owned_above, 0 | 2 | 4 | 6 | 8 | 10)
            && self
                .rarity
                .as_deref()
                .is_none_or(|value| matches!(value, "Common" | "Uncommon" | "Rare"))
            && self.needed_reward_keys.as_ref().is_none_or(|keys| {
                keys.len() <= 4000 && keys.iter().all(|id| Self::valid_group_id(id))
            })
            && self.pinned.len() <= 4000
            && self
                .pinned
                .iter()
                .all(|(id, grade)| Self::valid_group_id(id) && *grade <= 3)
            && matches!(
                self.sort.as_str(),
                "tier" | "name" | "count" | "ducats" | "platinum" | "ratio"
            )
            && matches!(self.direction, -1 | 1)
    }

    fn valid_group_id(id: &str) -> bool {
        id.starts_with("/Lotus/") && id.len() <= 512 && !id.chars().any(char::is_control)
    }

    #[cfg(any(windows, test))]
    fn matches_reward(&self, reward: &Reward, held: Option<&HashSet<&str>>) -> bool {
        self.rarity
            .as_deref()
            .is_none_or(|rarity| reward.rarity.as_deref() == Some(rarity))
            && self.reward_stock.is_none_or(|mode| {
                crate::reward_owned(held, reward.item_id.as_deref())
                    == Some(matches!(mode, RewardStock::Held))
            })
    }
}

#[cfg(any(windows, test))]
fn words(value: &str) -> Vec<String> {
    crate::item_catalog::fold(value)
        .split(|ch: char| {
            !ch.is_alphanumeric() && !matches!(ch, '\u{300}'..='\u{36f}' | '\'' | '’')
        })
        .filter_map(|word| {
            let word = word
                .replace(['\'', '’'], "")
                .replace(|ch: char| matches!(ch, '\u{300}'..='\u{36f}'), "");
            (!word.is_empty()).then_some(word)
        })
        .collect()
}

#[cfg(any(windows, test))]
fn matches_name(value: &str, terms: &[String]) -> bool {
    let labels = words(value);
    let joined = labels.concat();
    let query = terms.concat();
    let token_match = |label: &[String]| terms.iter().all(|word| label.contains(word));
    joined.contains(&query)
        || token_match(&labels)
        || labels
            .iter()
            .filter(|word| !matches!(word.as_str(), "prime" | "blueprint" | "schema"))
            .map(String::as_str)
            .collect::<String>()
            .contains(&query)
}

#[cfg(windows)]
pub(crate) fn prewarm(app: tauri::AppHandle) {
    crate::market_view::prewarm_bulk_prices(app);
}

#[cfg(windows)]
pub(crate) fn reward_prices(
    _app: &tauri::AppHandle,
    ids: impl IntoIterator<Item = String>,
) -> BTreeMap<String, f64> {
    crate::market_view::bulk_reward_prices(ids)
}
#[cfg(any(windows, test))]
fn expected(
    rewards: &[Reward],
    players: u8,
    value: impl Fn(&Reward) -> Option<f64>,
) -> Option<f64> {
    let total: f64 = rewards.iter().map(|reward| reward.chance).sum();
    if !total.is_finite() || (total - 100.0).abs() > 0.1 || !(1..=4).contains(&players) {
        return None;
    }
    let mut outcomes = rewards
        .iter()
        .map(|reward| {
            Some((
                value(reward).filter(|amount| amount.is_finite() && *amount >= 0.0)?,
                reward.chance,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    outcomes.sort_by(|left, right| left.0.total_cmp(&right.0));
    let mut cumulative = 0.0;
    let mut previous = 0.0;
    let mut mean = 0.0;
    for (amount, chance) in outcomes {
        cumulative += chance;
        let probability = (cumulative.min(total) / total).powi(i32::from(players));
        mean += amount * (probability - previous);
        previous = probability;
    }
    Some(mean)
}

#[cfg(windows)]
pub(crate) fn cards(
    app: &tauri::AppHandle,
    era: Option<&str>,
    players: u8,
    filters: &PickerFilters,
) -> Result<wfhelper_rust::overlay::RewardCards, String> {
    use wfhelper_rust::overlay::{RelicCard, RewardCards};
    let state = app.state::<Mutex<crate::Library>>();
    let mut library = state.lock().map_err(|error| error.to_string())?;
    if library.inventory_disabled {
        return Err("Connecte un inventaire pour afficher tes reliques.".into());
    }
    let update = crate::refresh_inventory(&mut library);
    let using_previous_inventory = update.is_err() && library.inventory.modified().is_some();
    if !using_previous_inventory {
        update?;
    }
    if library.inventory.modified().is_none() {
        return Err("Connecte un inventaire pour afficher tes reliques.".into());
    }
    let catalog = library
        .catalog
        .as_ref()
        .ok_or("Catalogue de reliques indisponible.")?;
    let bulk = crate::market_view::bulk_positive_prices();
    let scores = |entry: &relics::Entry| {
        let platinum = expected(&entry.rewards, players, |reward| {
            let id = reward.item_id.as_deref()?;
            if id == crate::FORMA_BLUEPRINT {
                return Some(0.0);
            }
            bulk.get(id).copied()
        });
        let ducats = expected(&entry.rewards, players, |reward| {
            let id = reward.item_id.as_deref();
            if id == Some(crate::FORMA_BLUEPRINT) {
                return Some(0.0);
            }
            reward
                .ducats
                .or_else(|| library.components.get(id?).and_then(|(_, value)| *value))
                .map(|value| value as f64)
        });
        (platinum, ducats)
    };
    let rows = recommendations(&library.inventory.rows, catalog, era, filters, scores);
    let scope = if players == 1 {
        "solo".into()
    } else {
        format!("{players} joueurs")
    };
    let era = era.unwrap_or("Ère indéterminée");
    let freshness = if using_previous_inventory {
        " · stock précédent"
    } else {
        ""
    };
    let total = rows.len();
    let cards = rows
        .into_iter()
        .take(wfhelper_rust::overlay::MAX_PICKER_CARDS)
        .map(|row| RelicCard {
            name: row
                .name
                .chars()
                .filter(|ch| !ch.is_control())
                .take(32)
                .collect(),
            refinement: row.quality,
            count: row.count,
            vaulted: row.vaulted,
            platinum: row.scores.0,
            ducats: row.scores.1,
        })
        .collect();
    let shown = total.min(wfhelper_rust::overlay::MAX_PICKER_CARDS);
    let listed = if total > shown {
        format!("{shown}/{total}")
    } else {
        shown.to_string()
    };
    let subtitle = format!("{era} · {listed} reliques · {scope}{freshness}");
    Ok(RewardCards::relic_picker(subtitle, cards))
}

#[cfg(any(windows, test))]
type Scores = (Option<f64>, Option<f64>);

#[cfg(any(windows, test))]
struct Recommendation {
    name: String,
    era: &'static str,
    quality: &'static str,
    total: u64,
    count: u64,
    vaulted: Option<bool>,
    scores: Scores,
}

#[cfg(any(windows, test))]
fn recommendations(
    inventory: &[(String, String, u64)],
    catalog: &relics::Catalog,
    era: Option<&str>,
    filters: &PickerFilters,
    scores: impl Fn(&relics::Entry) -> Scores,
) -> Vec<Recommendation> {
    fn by_scores(a: Scores, b: Scores) -> std::cmp::Ordering {
        let order =
            |a: Option<f64>, b: Option<f64>| b.unwrap_or(-1.0).total_cmp(&a.unwrap_or(-1.0));
        order(a.0, b.0).then_with(|| order(a.1, b.1))
    }
    let held = filters.reward_stock.map(|_| {
        inventory
            .iter()
            .filter(|(_, _, amount)| *amount > 0)
            .map(|(_, id, _)| id.as_str())
            .collect::<HashSet<_>>()
    });
    let mut search = words(&filters.query);
    let mut qualities = [false; 4];
    search.retain(|word| {
        let grade = match word.as_str() {
            "intact" | "intacte" => 0,
            "exceptional" | "exceptionnelle" => 1,
            "flawless" | "impeccable" => 2,
            "radiant" | "eclatante" => 3,
            _ => return true,
        };
        qualities[grade] = true;
        false
    });
    let mut rows: Vec<_> = relics::groups(inventory, Some(catalog))
        .into_iter()
        .filter(|group| match era {
            Some("Omnia") => group.era != "Requiem" && group.era != "Ère inconnue",
            Some(era) => group.era == era,
            None => true,
        })
        .filter_map(|group| {
            let group_id = group
                .variants
                .iter()
                .flatten()
                .next()
                .or_else(|| group.other.as_ref().map(|(id, _)| id));
            let refined_total = group.counts.into_iter().fold(0_u64, u64::saturating_add);
            if (filters.owned_above > 0 && refined_total <= u64::from(filters.owned_above))
                || filters
                    .needed_reward_keys
                    .as_ref()
                    .is_some_and(|keys| !group_id.is_some_and(|id| keys.contains(id)))
            {
                return None;
            }
            let vaulted = group.vaulted(catalog);
            let visible = match filters.vault.as_str() {
                "open" => vaulted == Some(false),
                "vaulted" => vaulted == Some(true),
                "unknown" => vaulted.is_none(),
                _ => true,
            };
            if !visible
                || (qualities.contains(&true)
                    && !qualities
                        .iter()
                        .zip(group.counts)
                        .any(|(enabled, count)| *enabled && count > 0))
            {
                return None;
            }
            if !search.is_empty()
                && !matches_name(&group.name, &search)
                && !group
                    .variants
                    .iter()
                    .flatten()
                    .chain(group.other.iter().map(|(id, _)| id))
                    .filter_map(|id| catalog.get(id))
                    .flat_map(|entry| &entry.rewards)
                    .any(|reward| matches_name(&reward.name, &search))
            {
                return None;
            }
            let preferred = filters.refinement.or_else(|| {
                if !filters.use_owned_refinement {
                    return None;
                }
                let pinned = group_id
                    .and_then(|id| filters.pinned.get(id))
                    .copied()
                    .filter(|grade| {
                        group
                            .counts
                            .get(usize::from(*grade))
                            .is_some_and(|count| *count > 0)
                    });
                pinned.or_else(|| {
                    group
                        .counts
                        .iter()
                        .rposition(|count| *count > 0)
                        .map(|grade| grade as u8)
                })
            });
            let candidates = group
                .variants
                .iter()
                .zip(group.counts)
                .enumerate()
                .rev()
                .filter_map(|(grade, (id, count))| {
                    if count == 0
                        || preferred.is_some_and(|selected| usize::from(selected) != grade)
                    {
                        return None;
                    }
                    Some((id.as_deref()?, count))
                })
                .chain(
                    group
                        .other
                        .iter()
                        .filter(|_| preferred.is_none())
                        .map(|(id, count)| (id.as_str(), *count)),
                );
            let (id, count, scores) = candidates
                .filter_map(|(id, count)| {
                    let entry = catalog.get(id)?;
                    if (filters.rarity.is_some() || filters.reward_stock.is_some())
                        && !entry
                            .rewards
                            .iter()
                            .any(|reward| filters.matches_reward(reward, held.as_ref()))
                    {
                        return None;
                    }
                    Some((id, count, scores(entry)))
                })
                .min_by(|a, b| by_scores(a.2, b.2))?;
            let total = if filters.refinement.is_some() {
                count
            } else {
                group.counts.into_iter().fold(
                    group.other.as_ref().map_or(0, |row| row.1),
                    u64::saturating_add,
                )
            };
            Some(Recommendation {
                name: group.name,
                era: group.era,
                quality: relics::variant(id).1,
                count,
                total,
                vaulted,
                scores,
            })
        })
        .collect();
    let order_era = |era| {
        ["Lith", "Meso", "Neo", "Axi", "Requiem"]
            .into_iter()
            .position(|label| label == era)
            .unwrap_or(5)
    };
    let direction = |order: std::cmp::Ordering| {
        if filters.direction < 0 {
            order.reverse()
        } else {
            order
        }
    };
    let metric = |left: Option<f64>, right: Option<f64>| match (left, right) {
        (Some(a), Some(b)) => direction(a.total_cmp(&b)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    };
    let ratio =
        |row: &Recommendation| Some(row.scores.1? / row.scores.0.filter(|value| *value > 0.0)?);
    let name_order = |a: &str, b: &str| {
        let number_split = |name: &str| {
            name.find(|ch: char| ch.is_ascii_digit())
                .unwrap_or(name.len())
        };
        let (prefix_a, digits_a) = a.split_at(number_split(a));
        let (prefix_b, digits_b) = b.split_at(number_split(b));
        prefix_a
            .cmp(prefix_b)
            .then_with(|| {
                digits_a
                    .parse::<u32>()
                    .ok()
                    .cmp(&digits_b.parse::<u32>().ok())
            })
            .then_with(|| a.cmp(b))
    };
    rows.sort_by(|a, b| {
        let era = order_era(a.era).cmp(&order_era(b.era));
        let name = name_order(&a.name, &b.name);
        let fallback = era.then(name);
        let primary = match filters.sort.as_str() {
            "tier" => direction(fallback),
            "name" => direction(name),
            "count" => direction(a.total.cmp(&b.total)),
            "ducats" => metric(a.scores.1, b.scores.1),
            "ratio" => metric(ratio(a), ratio(b)),
            _ => metric(a.scores.0, b.scores.0).then_with(|| metric(a.scores.1, b.scores.1)),
        };
        primary.then(fallback)
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_profit_keeps_missing_prices_distinct_from_zero() {
        let make = |name: &str, chance| Reward {
            name: name.into(),
            chance,
            item_id: None,
            rarity: None,
            image: None,
            ducats: None,
        };
        let rewards = [make("Forma", 75.0), make("Pièce", 25.0)];
        assert_eq!(
            expected(&rewards, 1, |row| Some(if row.name == "Forma" {
                0.0
            } else {
                40.0
            })),
            Some(10.0)
        );
        assert_eq!(
            expected(&rewards, 4, |row| (row.name == "Forma").then_some(0.0)),
            None
        );
        assert_eq!(expected(&rewards[1..], 1, |_| Some(40.0)), None);
        assert_eq!(
            expected(&rewards, 4, |row| Some(if row.name == "Forma" {
                0.0
            } else {
                40.0
            })),
            Some(27.34375)
        );
        assert_eq!(expected(&rewards, 0, |_| Some(40.0)), None);
    }

    #[test]
    fn planner_selectors_filter_owned_stock_without_changing_the_mission_era() {
        let config: PickerFilters = serde_json::from_value(serde_json::json!({
            "query":"système prime", "vault":"open", "refinement":0,
            "sort":"count", "direction":-1
        }))
        .unwrap();
        assert!(config.valid());
        let data = [
            (
                "T1VoidProjectionA2Bronze",
                "Lith A2 Intact",
                Some(false),
                11,
            ),
            (
                "T1VoidProjectionA10Bronze",
                "Lith A10 Intact",
                Some(false),
                22,
            ),
            ("T1VoidProjectionB1Bronze", "Lith B1 Intact", Some(true), 99),
            (
                "T1VoidProjectionB2Platinum",
                "Lith B2 Radiant",
                Some(false),
                98,
            ),
            ("T4VoidProjectionB3Bronze", "Axi B3 Intact", Some(false), 97),
            ("T1VoidProjectionB4Bronze", "Lith B4 Intact", None, 96),
        ];
        let projection = |name| format!("/Lotus/Types/Game/Projections/{name}");
        let catalog = relics::Catalog::parse(&Value::Array(
            data.iter()
                .map(|(id, name, vaulted, _)| {
                    serde_json::json!({"uniqueName":projection(id), "name":name, "vaulted":vaulted,
                "rewards":[{"item":{"name":"Schéma du système Prime"}, "chance":100.0}]})
                })
                .collect(),
        ))
        .unwrap();
        let stocks = data
            .iter()
            .map(|(id, _, _, count)| ("LevelKeys".into(), projection(id), *count))
            .collect::<Vec<_>>();
        let names = |filters: &PickerFilters| {
            recommendations(&stocks, &catalog, Some("Lith"), filters, |_| (None, None))
                .into_iter()
                .map(|row| row.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&config), ["Lith A10", "Lith A2"]);
        let reverse = PickerFilters {
            direction: 1,
            ..config.clone()
        };
        assert_eq!(names(&reverse), ["Lith A2", "Lith A10"]);
        assert!(names(&PickerFilters {
            query: "introuvable".into(),
            ..config.clone()
        })
        .is_empty());
        assert!(!PickerFilters {
            refinement: Some(5),
            ..config
        }
        .valid());
    }

    #[test]
    fn stock_threshold_and_reward_predicates_bind_to_the_owned_refinement() {
        let catalog = relics::Catalog::parse(&serde_json::json!([
            {"uniqueName":"/Lotus/Types/Game/Projections/T1VoidProjectionA1Bronze", "name":"Lith A1 Intact",
                "rewards":[{"item":{"name":"Known held","uniqueName":"/Lotus/Item/Held"}, "chance":100.0,"rarity":"Rare"}]},
            {"uniqueName":"/Lotus/Types/Game/Projections/T1VoidProjectionA1Platinum", "name":"Lith A1 Radiant",
                "rewards":[
                    {"item":{"name":"Known held","uniqueName":"/Lotus/Item/Held"}, "chance":50.0,"rarity":"Rare"},
                    {"item":{"name":"Known missing","uniqueName":"/Lotus/Item/Missing"}, "chance":40.0,"rarity":"Common"},
                    {"item":{"name":"Unknown"}, "chance":10.0,"rarity":"Rare"}]}
        ])).unwrap();
        let base = "/Lotus/Types/Game/Projections/T1VoidProjectionA1Bronze";
        let radiant = "/Lotus/Types/Game/Projections/T1VoidProjectionA1Platinum";
        let inventory = vec![
            ("LevelKeys".into(), base.into(), 5),
            ("LevelKeys".into(), radiant.into(), 1),
            ("MiscItems".into(), "/Lotus/Item/Held".into(), 1),
        ];
        let filters: PickerFilters = serde_json::from_value(serde_json::json!({
            "query":"", "vault":"any", "refinement":3, "sort":"count", "direction":-1,
            "owned_above":4, "reward_stock":"missing", "rarity":"Common"
        }))
        .unwrap();
        assert!(filters.valid());
        let rows = |filters: &PickerFilters| {
            recommendations(&inventory, &catalog, Some("Lith"), filters, |_| {
                (None, None)
            })
        };
        assert_eq!(
            rows(&filters)
                .iter()
                .map(|row| row.count)
                .collect::<Vec<_>>(),
            [1]
        );
        assert!(rows(&PickerFilters {
            owned_above: 6,
            ..filters.clone()
        })
        .is_empty());
        assert!(rows(&PickerFilters {
            rarity: Some("Rare".into()),
            ..filters.clone()
        })
        .is_empty());
        assert!(rows(&PickerFilters {
            refinement: Some(0),
            ..filters.clone()
        })
        .is_empty());
        let needed = PickerFilters {
            reward_stock: None,
            needed_reward_keys: Some(Default::default()),
            ..filters
        };
        assert!(rows(&needed).is_empty());
        assert_eq!(
            rows(&PickerFilters {
                needed_reward_keys: Some([base.to_owned()].into()),
                ..needed
            })
            .len(),
            1
        );
    }

    #[test]
    fn recommends_one_owned_refinement_per_relic_and_filters_the_current_era() {
        let projection = |name| format!("/Lotus/Types/Game/Projections/{name}");
        let ids = [
            projection("T1VoidProjectionA1Bronze"),
            projection("T1VoidProjectionA1Platinum"),
            projection("T4VoidProjectionB2Bronze"),
            projection("T5VoidProjectionImmortalC3Bronze"),
        ];
        let names = [
            "Lith A1 Intact",
            "Lith A1 Radiant",
            "Axi B2 Intact",
            "Requiem C3 Intact",
        ];
        let entries = ids.iter().zip(names).map(|(id, name)| serde_json::json!({
            "uniqueName":id, "name":name, "vaulted":true, "rewards":[{"item":{"name":"Forma Blueprint"}, "chance":100.0}]
        })).collect();
        let catalog = relics::Catalog::parse(&Value::Array(entries)).unwrap();
        let inventory = ids
            .into_iter()
            .zip([10, 2, 1, 1])
            .map(|(id, count)| ("LevelKeys".into(), id, count))
            .collect::<Vec<_>>();
        let scores = |entry: &relics::Entry| {
            (
                Some(if entry.name.starts_with("Axi") {
                    80.0
                } else if entry.name.ends_with("Radiant") {
                    20.0
                } else {
                    5.0
                }),
                Some(12.0),
            )
        };
        let lith = recommendations(
            &inventory,
            &catalog,
            Some("Lith"),
            &PickerFilters::default(),
            scores,
        );
        assert_eq!(lith.len(), 1);
        assert_eq!(
            (
                &*lith[0].name,
                lith[0].quality,
                lith[0].count,
                lith[0].vaulted,
                lith[0].scores.0
            ),
            ("Lith A1", "Éclatante", 2, Some(true), Some(20.0))
        );
        let pinned = PickerFilters {
            use_owned_refinement: true,
            pinned: BTreeMap::from([(projection("T1VoidProjectionA1Bronze"), 0)]),
            ..PickerFilters::default()
        };
        let matching = recommendations(&inventory, &catalog, Some("Lith"), &pinned, scores);
        assert_eq!(
            (matching[0].quality, matching[0].count, matching[0].total),
            ("Intacte", 10, 12)
        );
        let omnia = recommendations(
            &inventory,
            &catalog,
            Some("Omnia"),
            &PickerFilters::default(),
            scores,
        );
        assert_eq!(
            omnia
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            ["Axi B2", "Lith A1"]
        );
    }
}
