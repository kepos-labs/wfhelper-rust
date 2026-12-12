use std::{collections::BTreeMap, sync::LazyLock};

use serde::{Deserialize, Serialize};
use wfhelper_rust::recipes::Counts;

#[derive(Deserialize)]
struct PartDefinition(
    &'static str,
    u64,
    bool,
    Option<&'static str>,
    Vec<(&'static str, bool)>,
);

type CardCatalogue = BTreeMap<&'static str, Vec<PartDefinition>>;
static PARTS: LazyLock<CardCatalogue> = LazyLock::new(|| {
    let rows: Vec<(&str, Vec<PartDefinition>)> =
        serde_json::from_str(include_str!("item_catalog/mastery-card-components.json"))
            .expect("catalogue des composants des cartes de maîtrise");
    rows.into_iter().collect()
});

// Commercial sets omit raw materials and sometimes the weapons consumed by a pair.
pub(super) fn prerequisites(root: &str) -> impl Iterator<Item = (&'static str, u64)> {
    PARTS.get(root).into_iter().flatten().filter_map(|part| {
        (part.0.starts_with("/Lotus/Types/Items/") || part.0.starts_with("/Lotus/Weapons/"))
            .then_some((part.0, part.1))
    })
}

#[derive(Serialize)]
pub(super) struct CardPart {
    id: &'static str,
    name: &'static str,
    needed: u64,
    available: Option<String>,
    state: PartState,
    tradable: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum PartState {
    Building,
    Blueprint,
    Owned,
    Missing,
    Unknown,
}

pub(super) fn project(root: &str, inventory: Option<&(Counts, Counts)>) -> Vec<CardPart> {
    PARTS.get(root).into_iter().flatten().map(|definition| {
        let PartDefinition(id, needed, tradable, product, blueprints) = definition;
        let (available, state) = if let Some((stock, pending)) = inventory {
            let count = |id: &str| stock.get(id).copied().unwrap_or_default();
            let in_foundry = |id: &str| pending.get(id).copied().unwrap_or_default();
            let held_blueprints = |id: &str, reusable: bool| {
                if reusable { count(id) } else { count(id).saturating_sub(in_foundry(id)) }
            };
            let built_id = product.unwrap_or(id);
            let built = if let Some(&(blueprint, reusable)) = blueprints.iter().find(|&(key, _)| *key == built_id) {
                held_blueprints(blueprint, reusable)
            } else {
                count(built_id)
            };
            let state = if blueprints.iter().any(|&(blueprint, _)| in_foundry(blueprint) > 0) {
                PartState::Building
            } else if built >= *needed {
                PartState::Owned
            } else if blueprints.iter().any(|&(blueprint, reusable)| {
                blueprint != built_id && held_blueprints(blueprint, reusable) > 0
            }) {
                PartState::Blueprint
            } else {
                PartState::Missing
            };
            (Some(built.to_string()), state)
        } else {
            (None, PartState::Unknown)
        };
        CardPart { id, name: crate::item_catalog::name(id), needed: *needed, available, state, tradable: *tradable }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_marks_keep_pending_blueprint_and_built_stock_distinct() {
        let root = "/Lotus/Powersuits/Rhino/Rhino";
        let blueprint = "/Lotus/Types/Recipes/WarframeRecipes/RhinoBlueprint";
        let chassis = "/Lotus/Types/Recipes/WarframeRecipes/RhinoChassisComponent";
        let helmet = "/Lotus/Types/Recipes/WarframeRecipes/RhinoHelmetComponent";
        let systems = "/Lotus/Types/Recipes/WarframeRecipes/RhinoSystemsComponent";
        let helmet_blueprint = "/Lotus/Types/Recipes/WarframeRecipes/RhinoHelmetBlueprint";
        let systems_blueprint = "/Lotus/Types/Recipes/WarframeRecipes/RhinoSystemsBlueprint";
        let resource = "/Lotus/Types/Items/MiscItems/Neurode";
        let available = [blueprint, chassis, helmet_blueprint, systems_blueprint];
        let inventory = (
            available.into_iter().map(|id| (id.into(), 1)).collect(),
            Counts::from([(systems_blueprint.into(), 1)]),
        );
        let rows: BTreeMap<_, _> = project(root, Some(&inventory)).into_iter()
            .map(|row| (row.id, (row.state, row.available))).collect();
        let state_with = |state, count: &str| (state, Some(count.into()));
        assert_eq!(rows[blueprint], state_with(PartState::Owned, "1"));
        assert_eq!(rows[chassis], state_with(PartState::Owned, "1"));
        assert_eq!(rows[helmet], state_with(PartState::Blueprint, "0"));
        assert_eq!(rows[systems], state_with(PartState::Building, "0"));
        assert_eq!(rows[resource], state_with(PartState::Missing, "0"));
        assert!(project(root, None).into_iter().all(|row| row.state == PartState::Unknown && row.available.is_none()));
    }
}
