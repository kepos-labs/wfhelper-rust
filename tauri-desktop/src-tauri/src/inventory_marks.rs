use super::{all_definitions, equipment_status, prime_definitions, Definition, COMPONENTS};
use crate::{equipment_catalog, item_catalog::bundled_product, mastery_view};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
    time::UNIX_EPOCH,
};
use wfhelper_rust::{foundry, mastery, Inventory};

// Keep ambiguous parts out of the index, including shared subassemblies.
type Parents = BTreeMap<&'static str, Option<&'static str>>;

fn component(id: &str) -> bool {
    id.starts_with("/Lotus/Types/Recipes/") || id.contains("/Resources/Mechs/")
}

fn parents() -> &'static Parents {
    static INDEX: [OnceLock<Parents>; 2] = [const { OnceLock::new() }; 2];
    let graph = equipment_catalog::active();
    INDEX[usize::from(graph.is_some())].get_or_init(|| {
        let mut owners = Parents::new();
        let mut link = |root: &'static str, part: &'static str| {
            if !component(part) {
                return;
            }
            for key in [Some(part), bundled_product(part)].into_iter().flatten() {
                if key != root && component(key) {
                    owners
                        .entry(key)
                        .and_modify(|owner| {
                            if *owner != Some(root) {
                                *owner = None;
                            }
                        })
                        .or_insert(Some(root));
                }
            }
        };
        for Definition(root, _, parts, _) in all_definitions().values().copied() {
            for &(part, _) in parts {
                link(root, part);
            }
        }
        if let Some(graph) = graph {
            for (root, parts) in &graph.mastery_parts {
                for (part, _) in parts {
                    link(root, part);
                }
            }
        } else {
            for (root, parts) in COMPONENTS.iter() {
                for &(part, _) in parts {
                    link(root, part);
                }
            }
        }
        owners
    })
}

pub(crate) fn inventory_marks(inventory: &Inventory) -> (BTreeMap<String, String>, Option<i64>) {
    let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
    let next = foundry::pending_orders(inventory.snapshot())
        .into_iter()
        .filter_map(|order| order.deadline_ms)
        .filter(|&deadline| deadline > now)
        .min();
    let marks = project(
        inventory.snapshot(),
        inventory.rows.iter().map(|(_, id, _)| id.as_str()),
        now,
    );
    (marks, next)
}

fn project<'a>(
    snapshot: &serde_json::Value,
    rows: impl Iterator<Item = &'a str>,
    now: i64,
) -> BTreeMap<String, String> {
    let tracked: BTreeMap<_, _> = mastery::tracked_with_catalog(snapshot, |id| {
        let status = mastery_view::mastery_equipment_status(id);
        (status.mastery_cap, status.mastery_xp_per_rank)
    })
    .into_iter()
    .map(|row| (row.item_type, row))
    .collect();
    let ready: BTreeSet<_> = foundry::pending_orders(snapshot)
        .into_iter()
        .filter(|order| order.status(now) == foundry::DeadlineStatus::Ready)
        .filter_map(|order| bundled_product(&order.blueprint))
        .collect();
    // Electron parentMastery.itemMarksFor: C takes precedence over F. Built
    // equipment shows its own mastery, never its own parent-ownership badge.
    let letters = |root: &str, component: bool| {
        let row = tracked.get(root);
        let mut value = String::new();
        if equipment_status(root).vaulted == Some(true) {
            value.push('V');
        }
        if row.is_some_and(|item| {
            matches!((item.mastery_rank, item.max_rank),
            (Some(rank), Some(max)) if rank >= max)
        }) {
            value.push('M');
        }
        if component {
            if row.is_some_and(|item| item.owned) {
                value.push('C');
            } else if ready.contains(root) {
                value.push('F');
            }
        }
        value
    };
    let owners = parents();
    let gear: BTreeSet<_> = mastery_view::masterable_ids().collect();
    let mut result = BTreeMap::new();
    for id in rows {
        let product = bundled_product(id);
        let parent = owners
            .get(id)
            .or_else(|| product.and_then(|key| owners.get(key)))
            .copied()
            .unwrap_or_else(|| product.filter(|key| gear.contains(key)));
        let value = letters(parent.unwrap_or(id), parent.is_some());
        if !value.is_empty() {
            result.insert(id.to_owned(), value);
        }
    }
    for set in prime_definitions() {
        let value = letters(set.0, true);
        if !value.is_empty() {
            result.insert(format!("set:{}", set.0), value);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn component_marks_distinguish_ownership_mastery_and_completed_parent() {
        let gear = "/Lotus/Powersuits/Rhino/RhinoPrime";
        let part = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisBlueprint";
        let blueprint = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeBlueprint";
        let other = "/Lotus/Types/Recipes/WarframeRecipes/RhinoHelmetBlueprint";
        let material = "/Lotus/Types/Recipes/Components/FormaBlueprint";
        let mut snapshot = json!({
            "XPInfo": [{"ItemType": gear, "XP": 900000}],
            "PendingRecipes": [
                {"ItemType": blueprint, "CompletionDate": 1710000000000_i64},
                {"ItemType": material, "CompletionDate": 1710000000000_i64}
            ]
        });
        let marks = |data: &serde_json::Value, time| {
            project(
                data,
                [gear, part, blueprint, other, material].into_iter(),
                time,
            )
        };
        assert_eq!(marks(&snapshot, 1709999999999)[part], "VM");
        let ready = marks(&snapshot, 1710000000000);
        assert_eq!(ready[part], "VMF");
        assert_eq!(ready[blueprint], "VMF");
        assert_eq!(ready[&format!("set:{gear}")], "VMF");
        assert!(!ready.contains_key(other));
        assert!(!ready.contains_key(material));
        snapshot["Suits"] = json!([{"ItemType": gear, "XP": 0}]);
        let owned = marks(&snapshot, 1710000000000);
        assert_eq!(owned[gear], "VM");
        assert_eq!(owned[part], "VMC");
    }
}
