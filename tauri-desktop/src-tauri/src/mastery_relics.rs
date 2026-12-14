#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn relics_can_only_award_one_missing_piece_per_opening() {
        let drop = Pool {
            count: 1,
            chances: vec![0.25, 0.25],
        };
        assert_eq!(completion(&[1, 1], &[drop.clone()]).unwrap(), None);
        assert_eq!(
            completion(&[1, 1], &[Pool { count: 2, ..drop }]).unwrap(),
            Some((0.125, 2))
        );
    }

    #[test]
    fn counts_repeated_parts_and_distinguishes_unobtainable_from_computational_limit() {
        let same = Pool {
            count: 3,
            chances: vec![0.5],
        };
        assert_eq!(completion(&[2], &[same]).unwrap(), Some((0.5, 3)));
        assert_eq!(
            completion(
                &[1, 1],
                &[Pool {
                    count: 20,
                    chances: vec![0.5, 0.0]
                }]
            )
            .unwrap(),
            None
        );
        assert!(completion(
            &[1, 1],
            &[Pool {
                count: u64::MAX,
                chances: vec![0.5, 0.5]
            }]
        )
        .is_err());
    }

    #[test]
    fn matches_exact_prime_component_across_the_owned_relic_and_set_catalogues() {
        let rhino = "/Lotus/Powersuits/Rhino/RhinoPrime";
        let relic = "/Lotus/Types/Game/Projections/T1VoidProjectionYSilver";
        let part = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint";
        let catalog = relics::Catalog::parse(&json!([{
            "uniqueName":relic,"name":"Lith B1 Exceptional",
            "rewards":[{"chance":13,"item":{"name":"Rhino Prime Neuroptics Blueprint","uniqueName":part}}]
        }])).unwrap();
        let snapshot = json!({
            "MiscItems":[{"ItemType":relic,"ItemCount":2},
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisComponent","ItemCount":1}],
            "LevelKeys":[{"ItemType":relic,"ItemCount":2}],
            "Recipes":[
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeBlueprint","ItemCount":1}
            ],
            "PendingRecipes":[{"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeSystemsBlueprint"}]
        });
        let book = wfhelper_rust::recipes::parse_recipe_export(&json!({
            "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisBlueprint":{
                "resultType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisComponent","ingredients":[]
            }
        })).unwrap();
        let file = std::env::temp_dir().join(format!(
            "wfhelper-rhino-relic-{}-{}.json",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&file, snapshot.to_string()).unwrap();
        let inventory = Inventory::load(&file, None).unwrap().unwrap();
        std::fs::remove_file(file).unwrap();
        let report = project(&inventory, &catalog, &BTreeMap::from([(rhino, Some(6000))]), Some(&book));
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].copies, 2);
        assert_eq!(report.rows[0].xp, Some(6000));
        assert_eq!(report.rows[0].parts.iter().map(|row| row.id).collect::<Vec<_>>(), [part]);
        assert!((report.rows[0].chance - 0.2431).abs() < 1e-12);
        // The bundled recipe identifies the crafted chassis even before a refresh.
        let offline = project(&inventory, &catalog, &BTreeMap::from([(rhino, Some(6000))]), None);
        assert_eq!(offline.rows.len(), 1);
        assert_eq!(offline.rows[0].parts.iter().map(|row| row.id).collect::<Vec<_>>(), [part]);
        assert_eq!(offline.rows[0].chance, report.rows[0].chance);
        // An active recipe for a different product must not credit the old chassis.
        let mut changed = book;
        changed.values_mut().next().unwrap().product = "/Lotus/OtherChassis".into();
        assert!(project(&inventory, &catalog, &BTreeMap::from([(rhino, Some(6000))]), Some(&changed))
            .rows.is_empty());
        assert!(project(&inventory, &catalog, &BTreeMap::new(), None)
            .rows
            .is_empty());
    }
}
use crate::{inventory_sets, item_catalog, item_name, Inventory};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use wfhelper_rust::relics;

const MAX_TRANSITIONS: u64 = 2_000_000;

#[derive(Clone)]
struct Pool {
    count: u64,
    chances: Vec<f64>,
}

fn completion(needs: &[usize], pools: &[Pool]) -> Result<Option<(f64, u64)>, ()> {
    if needs.is_empty()
        || (0..needs.len()).any(|index| !pools.iter().any(|pool| pool.chances[index] > 0.0))
    {
        return Ok(None);
    }
    let mut offsets = Vec::new();
    let mut states = 1usize;
    for &need in needs {
        offsets.push(states);
        states = states
            .checked_mul(need.checked_add(1).ok_or(())?)
            .ok_or(())?;
    }
    let copies = pools
        .iter()
        .try_fold(0_u64, |sum, pool| sum.checked_add(pool.count))
        .ok_or(())?;
    let transitions = (states as u64)
        .checked_mul(copies)
        .and_then(|runs| runs.checked_mul(needs.len() as u64 + 1))
        .ok_or(())?;
    if transitions > MAX_TRANSITIONS {
        return Err(());
    }
    let mut current = vec![0.0; states];
    let mut next = vec![0.0; states];
    current[0] = 1.0;
    for pool in pools {
        let total: f64 = pool.chances.iter().sum();
        let scale = total.max(1.0);
        let miss = (1.0 - total).max(0.0);
        for _ in 0..pool.count {
            next.fill(0.0);
            for (state, &weight) in current.iter().enumerate() {
                if weight == 0.0 {
                    continue;
                }
                next[state] += weight * miss;
                for (index, &chance) in pool.chances.iter().enumerate() {
                    if chance == 0.0 {
                        continue;
                    }
                    let offset = offsets[index];
                    let progress = state / offset % (needs[index] + 1);
                    let target = if progress < needs[index] {
                        state + offset
                    } else {
                        state
                    };
                    next[target] += weight * chance / scale;
                }
            }
            std::mem::swap(&mut current, &mut next);
        }
    }
    let probability = current[states - 1].clamp(0.0, 1.0);
    Ok((probability > 0.0).then_some((probability, copies)))
}

#[derive(Serialize)]
pub(super) struct Report {
    rows: Vec<Route>,
    insufficient_catalog: usize,
    excessive_stock: usize,
}

#[derive(Serialize)]
struct Route {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    chance: f64,
    copies: u64,
    xp: Option<u64>,
    image: Option<String>,
    fallback_image: Option<String>,
    parts: Vec<Part>,
}

#[derive(Serialize)]
struct Part {
    id: &'static str,
    name: &'static str,
    missing: u64,
}

fn owned_pool_index<'a>(
    inventory: &'a Inventory,
    catalog: &'a relics::Catalog,
) -> BTreeMap<&'a str, Vec<(&'a str, u64, f64)>> {
    let mut index = BTreeMap::<_, Vec<_>>::new();
    for (id, count) in relics::owned(&inventory.rows) {
        if let Some(entry) = catalog.get(id) {
            for reward in &entry.rewards {
                if let Some(reward_id) = reward.item_id.as_deref() {
                    index
                        .entry(reward_id)
                        .or_default()
                        .push((id, count, reward.chance / 100.0));
                }
            }
        }
    }
    index
}

pub(super) fn project(
    inventory: &Inventory,
    catalog: &relics::Catalog,
    eligible: &BTreeMap<&str, Option<u64>>,
    recipes: Option<&wfhelper_rust::recipes::RecipeBook>,
) -> Report {
    let stock = owned_pool_index(inventory, catalog);
    let insufficient_catalog = relics::owned(&inventory.rows)
        .into_iter()
        .filter(|(id, _)| {
            catalog.get(id).is_none_or(|entry| {
                entry.rewards.is_empty()
                    || entry.rewards.iter().any(|reward| reward.item_id.is_none())
            })
        })
        .count();
    let mut result = Report {
        rows: Vec::new(),
        insufficient_catalog,
        excessive_stock: 0,
    };
    let ids: BTreeSet<_> = eligible.keys().copied().collect();
    for (id, _, parts) in inventory_sets::missing_mastery_set_parts(inventory, &ids, recipes, &[]) {
        if parts.is_empty() || parts.iter().any(|(part, _)| !stock.contains_key(part)) {
            continue;
        }
        let mut pools = BTreeMap::<_, Pool>::new();
        for (index, &(part, _)) in parts.iter().enumerate() {
            if let Some(rows) = stock.get(part) {
                for &(relic, count, chance) in rows {
                    let pool = pools.entry(relic).or_insert_with(|| Pool {
                        count,
                        chances: vec![0.0; parts.len()],
                    });
                    pool.chances[index] += chance;
                }
            }
        }
        let needs: Option<Vec<_>> = parts
            .iter()
            .map(|(_, count)| usize::try_from(*count).ok())
            .collect();
        let Some(needs) = needs else {
            result.excessive_stock += 1;
            continue;
        };
        let pools: Vec<_> = pools.into_values().collect();
        match completion(&needs, &pools) {
            Ok(Some((chance, copies))) => {
                let metadata = item_catalog::presentation(id);
                result.rows.push(Route {
                    id,
                    name: metadata.name,
                    category: super::category(id, None),
                    chance,
                    copies,
                    xp: eligible.get(id).copied().flatten(),
                    image: metadata.image,
                    fallback_image: metadata.fallback_image,
                    parts: parts
                        .into_iter()
                        .map(|(id, missing)| Part {
                            id,
                            name: item_name(id),
                            missing,
                        })
                        .collect(),
                });
            }
            Ok(None) => {}
            Err(()) => result.excessive_stock += 1,
        }
    }
    result.rows.sort_by(|first, second| {
        second
            .chance
            .total_cmp(&first.chance)
            .then(first.name.cmp(second.name))
    });
    result
}
