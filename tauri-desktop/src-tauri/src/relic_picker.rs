#[cfg(test)]
use serde_json::Value;
use std::collections::BTreeMap;
#[cfg(windows)]
use std::sync::Mutex;
#[cfg(windows)]
use tauri::Manager;
#[cfg(any(windows, test))]
use wfhelper_rust::relics;
use wfhelper_rust::relics::Reward;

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
    let rows = recommendations(&library.inventory.rows, catalog, era, scores);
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
    let subtitle = format!(
        "{era} · {} types · estimation {scope}{freshness}",
        rows.len()
    );
    let cards = rows
        .into_iter()
        .take(6)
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
    Ok(RewardCards::relic_picker(subtitle, cards))
}

#[cfg(any(windows, test))]
type Scores = (Option<f64>, Option<f64>);

#[cfg(any(windows, test))]
struct Recommendation {
    name: String,
    quality: &'static str,
    count: u64,
    vaulted: Option<bool>,
    scores: Scores,
}

#[cfg(any(windows, test))]
fn recommendations(
    inventory: &[(String, String, u64)],
    catalog: &relics::Catalog,
    era: Option<&str>,
    scores: impl Fn(&relics::Entry) -> Scores,
) -> Vec<Recommendation> {
    fn by_scores(a: Scores, b: Scores) -> std::cmp::Ordering {
        let order =
            |a: Option<f64>, b: Option<f64>| b.unwrap_or(-1.0).total_cmp(&a.unwrap_or(-1.0));
        order(a.0, b.0).then_with(|| order(a.1, b.1))
    }
    let mut rows: Vec<_> = relics::groups(inventory, Some(catalog))
        .into_iter()
        .filter(|group| match era {
            Some("Omnia") => group.era != "Requiem" && group.era != "Ère inconnue",
            Some(era) => group.era == era,
            None => true,
        })
        .filter_map(|group| {
            let (id, count, scores) = group
                .variants
                .iter()
                .zip(group.counts)
                .rev()
                .filter_map(|(id, count)| id.as_deref().filter(|_| count > 0).map(|id| (id, count)))
                .chain(group.other.iter().map(|(id, count)| (id.as_str(), *count)))
                .filter_map(|(id, count)| Some((id, count, scores(catalog.get(id)?))))
                .min_by(|a, b| by_scores(a.2, b.2))?;
            let vaulted = group.vaulted(catalog);
            Some(Recommendation {
                name: group.name,
                quality: relics::variant(id).1,
                count,
                vaulted,
                scores,
            })
        })
        .collect();
    rows.sort_by(|a, b| by_scores(a.scores, b.scores).then_with(|| a.name.cmp(&b.name)));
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
        let lith = recommendations(&inventory, &catalog, Some("Lith"), scores);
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
        let omnia = recommendations(&inventory, &catalog, Some("Omnia"), scores);
        assert_eq!(
            omnia
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            ["Axi B2", "Lith A1"]
        );
    }
}
