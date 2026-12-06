use crate::{foundry_view, Inventory};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use wfhelper_rust::{mastery, recipes};

#[derive(Debug, Serialize)]
pub(crate) struct Protection {
    required: u64,
    protected: u64,
    claims: Vec<Claim>,
}

#[derive(Debug, Serialize)]
struct Claim {
    chain: Vec<String>,
    names: Vec<String>,
    copies: u64,
}

struct Parent<'a> {
    id: &'a str,
    per_build: u64,
    output: u64,
}

struct Demand<'a> {
    parents: HashMap<&'a str, Vec<Parent<'a>>>,
    masterable: &'a HashSet<&'a str>,
    mastered: &'a HashSet<&'a str>,
    stock: &'a recipes::Counts,
    building: HashSet<&'a str>,
    memo: HashMap<&'a str, Option<(u64, Vec<&'a str>)>>,
}

impl<'a> Demand<'a> {
    fn outstanding(
        &mut self,
        id: &'a str,
        open: &mut HashSet<&'a str>,
    ) -> Option<(u64, Vec<&'a str>)> {
        if let Some(result) = self.memo.get(id) {
            return result.clone();
        }
        if open.len() >= 24 || !open.insert(id) {
            return None;
        }
        let own = u64::from(self.masterable.contains(id) && !self.mastered.contains(id));
        let mut demand = 0u64;
        let mut driver = 0;
        let mut chain = vec![id];
        let parents = self.parents.remove(id).unwrap_or_default();
        let result = (|| {
            for parent in &parents {
                let (above, route) = self.outstanding(parent.id, open)?;
                let units = above
                    .div_ceil(parent.output)
                    .checked_mul(parent.per_build)?;
                demand = demand.checked_add(units)?;
                if units > own && units > driver {
                    driver = units;
                    chain.truncate(1);
                    chain.extend(route);
                }
            }
            let owned = self.stock.get(id).copied().unwrap_or_default();
            let available = owned.saturating_add(u64::from(self.building.contains(id)));
            Some((own.max(demand).saturating_sub(available), chain))
        })();
        if !parents.is_empty() {
            self.parents.insert(id, parents);
        }
        open.remove(id);
        self.memo.insert(id, result.clone());
        result
    }
}

fn reserve_for(
    id: &str,
    book: &recipes::RecipeBook,
    stock: &recipes::Counts,
    pending: &recipes::Counts,
    masterable: &HashSet<&str>,
    mastered: &HashSet<&str>,
) -> Option<Protection> {
    let blueprint = book.get(id);
    let product = blueprint.map_or(id, |recipe| recipe.product.as_str());
    // Resources and whole-equipment blueprints do not stand in for recipe parts.
    if product.contains("/MiscItems/")
        || product.contains("/Research/")
        || (blueprint.is_some() && masterable.contains(product))
    {
        return Some(Protection {
            required: 0,
            protected: 0,
            claims: Vec::new(),
        });
    }
    let mut products: HashMap<_, Vec<_>> = HashMap::new();
    for recipe in book.values() {
        products
            .entry(recipe.product.as_str())
            .or_default()
            .push(recipe);
    }
    let mut parents: HashMap<_, Vec<_>> = HashMap::new();
    // Alternative recipes are not additive. Retain the minimum common demand
    // across alternatives so the advisory never reserves a discretionary route.
    for (product, choices) in &products {
        let output = choices.iter().map(|recipe| recipe.output).max()?.max(1);
        let mut common: HashMap<_, _> = choices
            .first()?
            .ingredients
            .iter()
            .map(|(part, count)| (part.as_str(), *count))
            .collect();
        for recipe in &choices[1..] {
            common.retain(|part, count| {
                let Some(other) = recipe.ingredients.get(*part) else {
                    return false;
                };
                *count = (*count).min(*other);
                true
            });
        }
        for (part, count) in common {
            parents.entry(part).or_default().push(Parent {
                id: product,
                per_build: count,
                output,
            });
        }
    }
    for links in parents.values_mut() {
        links.sort_by_key(|parent| parent.id);
    }
    let building = pending
        .keys()
        .filter_map(|blueprint| book.get(blueprint).map(|row| row.product.as_str()))
        .collect();
    let mut demand = Demand {
        parents,
        stock,
        building,
        masterable,
        mastered,
        memo: HashMap::new(),
    };
    let mut claims = Vec::new();
    let mut units = 0u64;
    let mut related = demand.parents.remove(product).unwrap_or_default();
    if product != id {
        for link in demand.parents.remove(id).unwrap_or_default() {
            if let Some(other) = related.iter_mut().find(|other| other.id == link.id) {
                other.per_build = other.per_build.max(link.per_build);
            } else {
                related.push(link);
            }
        }
    }
    related.sort_by_key(|parent| parent.id);
    for parent in related {
        let (above, route) = demand.outstanding(parent.id, &mut HashSet::from([product]))?;
        let needed = above
            .div_ceil(parent.output)
            .checked_mul(parent.per_build)?;
        units = units.checked_add(needed)?;
        if needed > 0 {
            claims.push((needed, route));
        }
    }
    let (output, reusable) =
        blueprint.map_or((1, false), |recipe| (recipe.output.max(1), recipe.reusable));
    let covered = if blueprint.is_some() {
        stock
            .get(product)
            .copied()
            .unwrap_or_default()
            .saturating_add(
                pending
                    .get(id)
                    .copied()
                    .unwrap_or_default()
                    .saturating_mul(output),
            )
    } else {
        0
    };
    let copies = |units: u64| {
        if reusable {
            u64::from(units > 0)
        } else {
            units.div_ceil(output)
        }
    };
    let required = copies(units.saturating_sub(covered));
    let mut owned = stock.get(id).copied().unwrap_or_default();
    if !reusable {
        owned = owned.saturating_sub(pending.get(id).copied().unwrap_or_default());
    }
    let protected = required.min(owned);
    claims.sort_by_key(|(units, chain)| (std::cmp::Reverse(*units), chain.len()));
    let mut remaining = required;
    let claims = claims
        .into_iter()
        .filter_map(|(units, route)| {
            let count = copies(units).min(remaining);
            remaining -= count;
            (count > 0).then(|| {
                let chain: Vec<_> = std::iter::once(product)
                    .chain(route)
                    .map(str::to_owned)
                    .collect();
                let names = chain
                    .iter()
                    .map(|id| crate::item_catalog::name(id).to_owned())
                    .collect();
                Claim {
                    chain,
                    names,
                    copies: count,
                }
            })
        })
        .collect();
    Some(Protection {
        required,
        protected,
        claims,
    })
}

pub(crate) fn for_sacrifice(
    id: &str,
    inventory: &Inventory,
    book: &recipes::RecipeBook,
) -> Option<Protection> {
    let snapshot = inventory.snapshot();
    if !has_mastery_history(snapshot) {
        return None;
    }
    if id.contains("/MiscItems/") || id.contains("/Research/") {
        return Some(Protection {
            required: 0,
            protected: 0,
            claims: Vec::new(),
        });
    }
    let masterable = crate::mastery_view::masterable_ids().collect();
    let tracked = mastery::tracked_with_catalog(snapshot, |id| {
        let status = crate::mastery_view::mastery_equipment_status(id);
        (status.mastery_cap, status.mastery_xp_per_rank)
    });
    let mastered = tracked
        .iter()
        .filter_map(|item| {
            (item
                .mastery_rank
                .zip(item.max_rank)
                .is_some_and(|(rank, cap)| rank >= cap))
            .then_some(item.item_type)
        })
        .collect();
    let (stock, pending) = foundry_view::craft_inventory(inventory);
    reserve_for(id, book, &stock, &pending, &masterable, &mastered)
}

fn has_mastery_history(snapshot: &serde_json::Value) -> bool {
    snapshot
        .get("XPInfo")
        .is_some_and(serde_json::Value::is_array)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLADE: &str = "/Lotus/Types/Recipes/Weapons/WeaponParts/InfTransformClawsWeaponBlade";
    const BLUEPRINT: &str =
        "/Lotus/Types/Recipes/Weapons/WeaponParts/InfTransformClawsWeaponBladeBlueprint";
    const KERATINOS: &str =
        "/Lotus/Weapons/Infested/Melee/InfTransformClaw/InfTransformClawsWeapon";
    const KERATINOS_BLUEPRINT: &str = "/Lotus/Types/Recipes/Weapons/InfTransformClawsBlueprint";

    fn recipe(product: &str, ingredients: &[(&str, u64)]) -> recipes::Recipe {
        recipes::Recipe {
            product: product.into(),
            output: 1,
            credits: 0,
            credits_known: true,
            duration_seconds: None,
            reusable: false,
            ingredients: ingredients
                .iter()
                .map(|(id, count)| (id.to_string(), *count))
                .collect(),
        }
    }

    #[test]
    fn keratinos_sacrifice_protects_the_exact_available_blueprint_until_its_parent_is_covered() {
        let book = recipes::RecipeBook::from([
            (BLUEPRINT.into(), recipe(BLADE, &[])),
            (KERATINOS_BLUEPRINT.into(), recipe(KERATINOS, &[(BLADE, 2)])),
        ]);
        let stock = recipes::Counts::from([(BLUEPRINT.into(), 1)]);
        let masterable = HashSet::from([KERATINOS]);
        let plan = reserve_for(
            BLUEPRINT,
            &book,
            &stock,
            &Default::default(),
            &masterable,
            &Default::default(),
        )
        .unwrap();
        assert_eq!(plan.required, 2);
        assert_eq!(plan.protected, 1);
        assert_eq!(plan.claims[0].chain, [BLADE, KERATINOS]);
        let mastered = HashSet::from([KERATINOS]);
        assert_eq!(
            reserve_for(
                BLUEPRINT,
                &book,
                &stock,
                &Default::default(),
                &masterable,
                &mastered
            )
            .unwrap()
            .required,
            0
        );
        let building = recipes::Counts::from([(KERATINOS_BLUEPRINT.into(), 1)]);
        assert_eq!(
            reserve_for(
                BLUEPRINT,
                &book,
                &stock,
                &building,
                &masterable,
                &Default::default()
            )
            .unwrap()
            .required,
            0
        );
        let building = recipes::Counts::from([(BLUEPRINT.into(), 1)]);
        let plan = reserve_for(
            BLUEPRINT,
            &book,
            &stock,
            &building,
            &masterable,
            &Default::default(),
        )
        .unwrap();
        assert_eq!((plan.required, plan.protected), (1, 0));
    }

    #[test]
    fn alternatives_are_not_added_and_cycles_are_not_reported_as_confirmed() {
        let mut book = recipes::RecipeBook::from([
            (BLUEPRINT.into(), recipe(BLADE, &[])),
            (KERATINOS_BLUEPRINT.into(), recipe(KERATINOS, &[(BLADE, 2)])),
            ("/alternative".into(), recipe(KERATINOS, &[(BLADE, 3)])),
        ]);
        let stock = recipes::Counts::from([(BLUEPRINT.into(), 4)]);
        let masterable = HashSet::from([KERATINOS]);
        let call = |book: &recipes::RecipeBook| {
            reserve_for(
                BLUEPRINT,
                book,
                &stock,
                &Default::default(),
                &masterable,
                &Default::default(),
            )
        };
        assert_eq!(call(&book).unwrap().required, 2);
        book.insert("/alternative".into(), recipe(KERATINOS, &[("/other", 3)]));
        assert_eq!(call(&book).unwrap().required, 0);
        book.remove("/alternative");
        book.insert("/cycle".into(), recipe(BLADE, &[(KERATINOS, 1)]));
        book.insert(BLUEPRINT.into(), recipe(BLADE, &[(KERATINOS, 1)]));
        assert!(call(&book).is_none());
    }

    #[test]
    fn absent_or_malformed_mastery_history_is_not_an_observed_empty_history() {
        assert!(!has_mastery_history(&serde_json::json!({})));
        assert!(!has_mastery_history(&serde_json::json!({"XPInfo": {}})));
        assert!(has_mastery_history(&serde_json::json!({"XPInfo": []})));
    }
}
