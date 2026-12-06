use crate::item_catalog;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};
use wfhelper_rust::Inventory;

const DATA: &str = include_str!("item_catalog/prime-sets.json");

#[derive(Deserialize)]
struct Definition(&'static str, &'static str, Vec<(&'static str, u64)>);

static DEFINITIONS: LazyLock<Vec<Definition>> =
    LazyLock::new(|| serde_json::from_str(DATA).expect("catalogue des ensembles Prime"));

#[derive(Serialize)]
pub(crate) struct PrimeSet {
    id: &'static str,
    category: &'static str,
    name: String,
    quantity: String,
    image: Option<String>,
    fallback_image: Option<String>,
    parts: Vec<Part>,
}

#[derive(Serialize)]
struct Part {
    id: &'static str,
    name: &'static str,
    required: String,
    owned: String,
}

pub(crate) fn prime_sets(inventory: &Inventory) -> Vec<PrimeSet> {
    if inventory.modified().is_none() {
        return Vec::new();
    }
    let stock = stock_by_item(&inventory.rows);
    let pending = wfhelper_rust::foundry::pending_orders(inventory.snapshot())
        .into_iter()
        .fold(BTreeMap::<String, u64>::new(), |mut counts, order| {
            *counts.entry(order.blueprint).or_default() += 1;
            counts
        });
    DEFINITIONS
        .iter()
        .filter_map(|definition| set_view(definition, &stock, &pending))
        .collect()
}

fn stock_by_item(rows: &[(String, String, u64)]) -> BTreeMap<&str, u64> {
    let mut stock = BTreeMap::<&str, u64>::new();
    for (category, id, count) in rows {
        if matches!(category.as_str(), "MiscItems" | "Recipes") {
            let available = stock.entry(id).or_default();
            *available = (*available).max(*count);
        }
    }
    stock
}

fn part_owned(id: &str, stock: &BTreeMap<&str, u64>, pending: &BTreeMap<String, u64>) -> u64 {
    let count = stock.get(id).copied().unwrap_or_default();
    if id.ends_with("Blueprint") {
        return count.saturating_sub(pending.get(id).copied().unwrap_or_default());
    }
    // The catalog uses bare weapon part IDs. Some snapshots mirror them under
    // a Blueprint suffix. This is one stack seen under either spelling.
    let alias = format!("{id}Blueprint");
    let alias_count = stock.get(alias.as_str()).copied().unwrap_or_default();
    count.max(alias_count.saturating_sub(pending.get(alias.as_str()).copied().unwrap_or_default()))
}

fn set_view(
    definition: &Definition,
    stock: &BTreeMap<&str, u64>,
    pending: &BTreeMap<String, u64>,
) -> Option<PrimeSet> {
    let Definition(id, category, components) = definition;
    let mut complete = u64::MAX;
    let mut any_owned = false;
    let parts = components
        .iter()
        .map(|&(id, required)| {
            let owned = part_owned(id, stock, pending);
            any_owned |= owned > 0;
            complete = complete.min(owned / required);
            Part {
                id,
                name: item_catalog::name(id),
                required: required.to_string(),
                owned: owned.to_string(),
            }
        })
        .collect();
    if !any_owned {
        return None;
    }
    let metadata = item_catalog::presentation(id);
    Some(PrimeSet {
        id,
        category,
        name: format!("Ensemble {}", metadata.name),
        quantity: complete.to_string(),
        image: metadata.image,
        fallback_image: metadata.fallback_image,
        parts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prime_warframe_needs_tradeable_blueprints_and_excludes_pending_copies() {
        let rhino = DEFINITIONS
            .iter()
            .find(|row| row.0 == "/Lotus/Powersuits/Rhino/RhinoPrime")
            .unwrap();
        let count = |s| format!("/Lotus/Types/Recipes/WarframeRecipes/RhinoPrime{s}");
        let ids = [
            count("Blueprint"),
            count("ChassisBlueprint"),
            count("HelmetBlueprint"),
            count("SystemsBlueprint"),
            count("ChassisComponent"),
        ];
        let mut stock = ids
            .iter()
            .map(|id| (id.as_str(), 2))
            .collect::<BTreeMap<_, _>>();
        let pending = BTreeMap::from([(ids[2].clone(), 1)]);
        assert_eq!(set_view(rhino, &stock, &pending).unwrap().quantity, "1");
        stock.remove(ids[1].as_str());
        assert_eq!(set_view(rhino, &stock, &pending).unwrap().quantity, "0");
    }

    #[test]
    fn repeated_parts_divide_stock_and_variant_spellings_are_not_added() {
        const ROOT: &str = "/Lotus/Mock";
        const PART: &str = "/Lotus/Part";
        let definition = Definition(ROOT, "Primary", vec![(PART, 2), ("/Lotus/Other", 1)]);
        let rows = [
            ("MiscItems".into(), PART.into(), 5),
            ("Recipes".into(), PART.into(), 5),
            ("Recipes".into(), "/Lotus/PartBlueprint".into(), 5),
            ("MiscItems".into(), "/Lotus/Other".into(), 9),
        ];
        let set = set_view(&definition, &stock_by_item(&rows), &BTreeMap::new()).unwrap();
        assert_eq!(set.parts[0].owned, "5");
        assert_eq!(set.quantity, "2");
    }
}
