use crate::item_catalog;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
use wfhelper_rust::{Inventory, recipes::RecipeBook};

#[path = "stock_protection.rs"]
pub(crate) mod stock_protection;

#[path = "inventory_marks.rs"]
mod marks;
pub(crate) use marks::inventory_marks;

const DATA: &str = include_str!("item_catalog/prime-sets.json");
const MASTERY_DATA: &str = include_str!("item_catalog/mastery-sets.json");

#[derive(Deserialize)]
struct Definition(
    &'static str,
    &'static str,
    Vec<(&'static str, u64)>,
    #[serde(default)] Option<&'static str>,
);

static DEFINITIONS: LazyLock<Vec<Definition>> =
    LazyLock::new(|| serde_json::from_str(DATA).expect("catalogue des ensembles Prime"));
static MASTERY_DEFINITIONS: LazyLock<Vec<Definition>> = LazyLock::new(|| {
    serde_json::from_str(MASTERY_DATA).expect("catalogue des ensembles de maîtrise")
});
fn project_sets(rows: &'static [crate::equipment_catalog::Set]) -> Vec<Definition> {
    rows.iter().map(|(id, category, parts)| Definition(id, category,
        parts.iter().map(|(part,n)| (part.as_str(), *n)).collect(), None)).collect()
}

fn prime_definitions() -> &'static [Definition] {
    static LIVE: std::sync::OnceLock<Vec<Definition>> = std::sync::OnceLock::new();
    let Some(graph) = crate::equipment_catalog::active() else { return &DEFINITIONS };
    LIVE.get_or_init(|| project_sets(&graph.prime_sets))
}

fn all_definitions() -> &'static BTreeMap<&'static str, &'static Definition> {
    static LIVE: std::sync::OnceLock<Vec<Definition>> = std::sync::OnceLock::new();
    static INDEX: [std::sync::OnceLock<BTreeMap<&str, &Definition>>;2] = [const {std::sync::OnceLock::new()};2];
    let graph = crate::equipment_catalog::active();
    INDEX[usize::from(graph.is_some())].get_or_init(|| {
        let additional = graph.map(|g| LIVE.get_or_init(|| project_sets(&g.mastery_sets)));
        // The bundled non-Prime sets include hand-curated Electron overrides.
        prime_definitions().iter().chain(additional.into_iter().flatten())
            .chain(MASTERY_DEFINITIONS.iter()).map(|row| (row.0,row)).collect()
    })
}

// WFHelper 2.1.1 keeps these masterable despite their SpecialItems classification.
pub(crate) const VENARI_MASTERY_IDS: [&str; 2] = [
    "/Lotus/Powersuits/Khora/Kavat/KhoraKavatPowerSuit",
    "/Lotus/Powersuits/Khora/Kavat/KhoraPrimeKavatPowerSuit",
];

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct EquipmentStatus {
    pub(crate) prime: Option<bool>,
    pub(crate) vaulted: Option<bool>,
    pub(crate) mastery_required: Option<u16>,
    pub(crate) mastery_cap: Option<u8>,
    pub(crate) mastery_xp_per_rank: Option<u64>,
}

pub(crate) fn equipment_status(id: &str) -> EquipmentStatus {
    if let Some(variant) = VENARI_MASTERY_IDS.iter().position(|&entry| entry == id) {
        return EquipmentStatus {
            prime: Some(variant == 1),
            mastery_cap: Some(30),
            mastery_xp_per_rank: Some(200),
            ..EquipmentStatus::default()
        };
    }
    if let Some(status) = crate::equipment_catalog::active().and_then(|graph| graph.status(id)) {
        return status;
    }
    static STATUS: LazyLock<BTreeMap<&str, EquipmentStatus>> = LazyLock::new(|| {
        let flag = |raw| match raw { "0" => Some(false), "1" => Some(true), _ => None };
        include_str!("item_catalog/mastery-equipment-status.tsv").lines().filter_map(|row| {
            let mut fields = row.split('\t');
            let id = fields.next()?;
            Some((id, EquipmentStatus {
                prime: flag(fields.next()?),
                vaulted: flag(fields.next()?),
                mastery_required: fields.next()?.parse().ok(),
                mastery_cap: fields.next()?.parse().ok(),
                mastery_xp_per_rank: fields.next()?.parse().ok(),
            }))
        }).collect()
    });
    STATUS.get(id).copied().unwrap_or_default()
}

pub(crate) fn dojo_research(id: &str) -> Option<Option<u64>> {
    static DOJO: LazyLock<BTreeMap<&str, Option<u64>>> = LazyLock::new(|| {
        include_str!("item_catalog/mastery-dojo-research.tsv").lines().filter_map(|row| {
            let mut fields = row.split('\t');
            Some((fields.next()?, fields.next()?.parse().ok()))
        }).collect()
    });
    DOJO.get(id).copied()
}

type MissingParts = Vec<(&'static str, u64)>;

#[derive(Serialize)]
pub(crate) struct PrimeSet {
    pub(crate) id: &'static str,
    category: &'static str,
    name: String,
    prime: Option<bool>,
    vaulted: Option<bool>,
    parts_owned: usize,
    parts_total: usize,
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

pub(crate) fn is_prime_part(id: &str) -> bool {
    type Parts = std::sync::OnceLock<BTreeSet<&'static str>>;
    static PARTS: [Parts;2] = [const {Parts::new()};2];
    PARTS[usize::from(crate::equipment_catalog::active().is_some())].get_or_init(||
        prime_definitions().iter().flat_map(|definition| definition.2.iter().map(|(part, _)| *part)).collect()
    ).contains(id)
}

/// Resolve a Prime weapon blueprint through the catalogue's exact set membership.
pub(crate) fn prime_weapon_blueprint_name(id: &str) -> Option<&'static str> {
    const WEAPON_RECIPE: &str = "/Lotus/Types/Recipes/Weapons/";
    let recipe = id.strip_prefix(WEAPON_RECIPE)?;
    if recipe.contains('/') || !recipe.ends_with("Blueprint") {
        return None;
    }
    type Owners = std::sync::OnceLock<BTreeMap<&'static str, Option<&'static str>>>;
    static OWNERS: [Owners;2] = [const {Owners::new()};2];
    let owners = OWNERS[usize::from(crate::equipment_catalog::active().is_some())].get_or_init(|| {
        let mut owners = BTreeMap::new();
        for definition in prime_definitions().iter().filter(|definition| definition.0.starts_with("/Lotus/Weapons/")) {
            for &(part, _) in &definition.2 {
                owners.entry(part).and_modify(|owner| {
                    if *owner != Some(definition.0) { *owner = None; }
                }).or_insert(Some(definition.0));
            }
        }
        owners
    });
    let weapon = owners.get(id).copied().flatten()?;
    let name = crate::item_name(weapon);
    (name != weapon.rsplit('/').next().unwrap_or(weapon) && !name.is_empty()).then_some(name)
}

/// Include missing pieces for comparisons, without adding them to the owned stock.
pub(crate) fn market_sets(owned: &BTreeSet<String>) -> impl Iterator<Item = (&'static str, &'static [(&'static str, u64)])> + '_ {
    prime_definitions().iter()
        .filter(move |definition| definition.2.iter().any(|(id, _)| {
            owned.contains(*id) || (!id.ends_with("Blueprint") && owned.contains(&format!("{id}Blueprint")))
        }))
        .map(|definition| (definition.0, definition.2.as_slice()))
}

pub(crate) fn prime_sets(inventory: &Inventory, pending: &BTreeMap<String, u64>) -> Vec<PrimeSet> {
    collect_sets(inventory, false, pending)
}

pub(crate) fn incomplete_sets(inventory: &Inventory) -> Vec<PrimeSet> {
    collect_sets(inventory, true, &pending_blueprints(inventory))
}

#[derive(Clone, Copy, Serialize)]
pub(crate) struct MasteryParts {
    #[serde(skip)]
    pub(crate) collection_owned: usize,
    pub(crate) built: usize,
    pub(crate) craftable: Option<usize>,
    pub(crate) total: usize,
}

type ComponentList = (&'static str, Vec<(&'static str, u64)>);
static COMPONENTS: LazyLock<Vec<ComponentList>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("item_catalog/mastery-component-counts.json"))
        .expect("catalogue des composants de maîtrise")
});

// Only the crafted product contributes to the "built" counter. Knowing a
// blueprint/product link does not imply a recipe is available to build it.
fn mastery_product<'a>(id: &str, recipes: Option<&'a RecipeBook>) -> Option<&'a str> {
    recipes.and_then(|book| book.get(id)).map(|recipe| recipe.product.as_str())
        .or_else(|| crate::equipment_catalog::active()?.prime_products.get(id).map(String::as_str))
}

pub(crate) fn mastery_parts(
    inventory: &Inventory,
    recipes: Option<&RecipeBook>,
) -> BTreeMap<&'static str, MasteryParts> {
    let stock = stock_by_item(&inventory.rows);
    let all = all_definitions();
    let projected;
    let components = if let Some(graph) = crate::equipment_catalog::active() {
        projected = graph.mastery_parts.iter().filter(|(root,_)| !all.contains_key(root.as_str()))
            .map(|(root,parts)| (root.as_str(), parts.iter().map(|(id,n)| (id.as_str(),*n)).collect())).collect::<Vec<ComponentList>>();
        &projected
    } else { &*COMPONENTS };
    let rows = all
        .values()
        .map(|Definition(root, _, parts, _)| (*root, parts.as_slice()))
        .chain(components.iter().map(|(root, parts)| (*root, parts.as_slice())));
    let masterable: BTreeSet<_> = crate::equipment_catalog::ids().collect();
    let equipment_ids = rows.clone().flat_map(|(_, parts)| parts.iter())
        .map(|&(id, _)| id)
        .filter(|id| is_equipment_part(id, &masterable));
    let equipment = sellable_equipment(inventory.snapshot(), equipment_ids);
    let craftable_output = recipes.map(|book| {
        let (stock, pending) = crate::foundry_view::craft_inventory(inventory);
        let mut output = BTreeMap::<&str, u64>::new();
        for (blueprint, recipe) in book {
            let held = stock.get(blueprint).copied().unwrap_or_default();
            let copies = if recipe.reusable && held > 0 {
                u64::MAX
            } else {
                held.saturating_sub(pending.get(blueprint).copied().unwrap_or_default())
            };
            if copies == 0 {
                continue;
            }
            let builds = recipe.ingredients.iter().fold(copies, |limit, (id, needed)| {
                let available = stock.get(id).copied().unwrap_or_default();
                limit.min(available.checked_div(*needed).unwrap_or(u64::MAX))
            });
            let units = builds.saturating_mul(recipe.output);
            output.entry(recipe.product.as_str()).and_modify(|previous| *previous = (*previous).max(units)).or_insert(units);
        }
        output
    });
    rows.map(|(root, components)| {
        let mut summary = MasteryParts {
            collection_owned: 0, built: 0, craftable: craftable_output.as_ref().map(|_| 0), total: 0,
        };
        for &(part, required) in components {
            let product = mastery_product(part, recipes);
            let crafted = product.filter(|&id| id != part && id != root).and_then(|id| stock.get(id).copied());
            let held = equipment.get(part).copied().or(crafted).unwrap_or_else(|| {
                if part.ends_with("Blueprint") { 0 } else { stock.get(part).copied().unwrap_or_default() }
            });
            summary.collection_owned += usize::from(held >= required);
            if product == Some(root) {
                continue;
            }
            summary.total += 1;
            if held >= required {
                summary.built += 1;
            } else if let Some((count, outputs)) = summary.craftable.as_mut().zip(craftable_output.as_ref()) {
                let id = product.unwrap_or(part);
                let ready = if ["/MiscItems/", "/Research/", "/Gems/"].iter().any(|segment| id.contains(segment)) {
                    0
                } else {
                    outputs.get(id).copied().unwrap_or_default()
                };
                *count += usize::from(ready >= required - held);
            }
        }
        (root, summary)
    }).collect()
}

pub(crate) fn has_mastery_set(id: &str) -> bool {
    all_definitions().contains_key(id)
}

pub(crate) fn missing_mastery_set_parts<'a>(
    inventory: &'a Inventory,
    eligible: &'a BTreeSet<&'a str>,
    recipes: Option<&'a RecipeBook>,
    market_sets: &'a [(&'static str, &'static str, MissingParts)],
) -> impl Iterator<Item = (&'static str, &'static str, MissingParts)> + 'a {
    let stock = stock_by_item(&inventory.rows);
    let pending = pending_blueprints(inventory);
    let definitions = eligible.iter().filter_map(|id| all_definitions().get(id).copied());
    let equipment = sellable_equipment(inventory.snapshot(), equipment_part_ids(definitions.clone()));
    definitions.map(|d| (d.0, d.1, &d.2))
        .chain(market_sets.iter().map(|(id, category, parts)| (*id, *category, parts)))
        .map(move |(root, category, components)| {
            let missing = components
                .iter()
                .filter_map(|&(id, required)| {
                    let crafted = mastery_product(id, recipes)
                        .or_else(|| crate::item_catalog::bundled_product(id))
                        .filter(|&product| product != id && product != root)
                        .and_then(|product| stock.get(product).copied())
                        .unwrap_or_default();
                    let available = equipment
                        .get(id)
                        .copied()
                        .unwrap_or_else(|| part_owned(id, &stock, &pending));
                    let in_foundry = pending.get(id).copied().unwrap_or_default();
                    let unfilled = required.saturating_sub(available.saturating_add(crafted).saturating_add(in_foundry));
                    (unfilled > 0).then_some((id, unfilled))
                })
                .collect::<MissingParts>();
            (root, category, missing)
        })
}

fn equipment_part_ids<'a>(
    definitions: impl Iterator<Item = &'a Definition> + 'a,
) -> impl Iterator<Item = &'static str> + 'a {
    let masterable: BTreeSet<_> = crate::equipment_catalog::ids().collect();
    definitions
        .flat_map(|definition| &definition.2)
        .map(|&(id, _)| id)
        .filter(move |id| is_equipment_part(id, &masterable))
}

fn is_equipment_part(id: &str, masterable: &BTreeSet<&str>) -> bool {
    masterable.contains(id) || id.contains("/SentinelPowersuits/") || id.contains("/SentinelWeapons/")
}

pub(crate) fn pending_blueprints(inventory: &Inventory) -> BTreeMap<String, u64> {
    wfhelper_rust::foundry::pending_orders(inventory.snapshot())
        .into_iter()
        .fold(BTreeMap::<String, u64>::new(), |mut counts, order| {
            *counts.entry(order.blueprint).or_default() += 1;
            counts
        })
}

fn collect_sets(inventory: &Inventory, incomplete_only: bool, pending: &BTreeMap<String, u64>) -> Vec<PrimeSet> {
    if inventory.modified().is_none() {
        return Vec::new();
    }
    let stock = stock_by_item(&inventory.rows);
    let mut definitions: BTreeMap<_, _> = prime_definitions()
        .iter()
        .map(|definition| (definition.0, definition))
        .collect();
    let equipment = incomplete_only.then(|| {
        definitions.extend(all_definitions());
        sellable_equipment(inventory.snapshot(), equipment_part_ids(all_definitions().values().copied()))
    });
    definitions
        .into_values()
        .filter_map(|definition| {
            set_view(
                definition,
                &stock,
                pending,
                equipment.as_ref(),
                incomplete_only,
            )
        })
        .collect()
}

fn sellable_equipment<'a>(
    snapshot: &Value,
    ids: impl IntoIterator<Item = &'a str>,
) -> BTreeMap<&'a str, u64> {
    let mut counts: BTreeMap<_, u64> = ids.into_iter().map(|id| (id, 0)).collect();
    const COLLECTIONS: &[&str] = &[
        "Suits",
        "LongGuns",
        "Pistols",
        "Melee",
        "Sentinels",
        "SentinelWeapons",
        "SpaceSuits",
        "SpaceGuns",
        "SpaceMelee",
        "MechSuits",
    ];
    const RANK_FIELDS: &[&str] = &[
        "XP",
        "Rank",
        "ItemLevel",
        "Level",
        "CurrentLevel",
        "CurrentRank",
        "ItemRank",
        "FusionLevel",
        "UpgradeLevel",
        "UpgradeRank",
        "ModRank",
        "ArcaneRank",
    ];
    for collection in COLLECTIONS {
        for entry in snapshot[collection].as_array().into_iter().flatten() {
            let Some(id) = entry["ItemType"].as_str() else {
                continue;
            };
            let Some(count) = counts.get_mut(id) else {
                continue;
            };
            if entry["ModularParts"].is_array()
                || entry["AccountBound"] == true
                || RANK_FIELDS.iter().any(|key| {
                    let value = &entry[key];
                    value
                        .as_f64()
                        .or_else(|| value.as_str()?.parse().ok())
                        .is_some_and(|rank| rank > 0.0)
                })
            {
                continue;
            }
            *count = count.saturating_add(entry["ItemCount"].as_u64().unwrap_or(1));
        }
    }
    counts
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

pub(crate) struct RewardSetProgress<'a> {
    stock: BTreeMap<&'a str, u64>,
    pending: BTreeMap<String, u64>,
}

impl<'a> RewardSetProgress<'a> {
    pub(crate) fn new(inventory: &'a Inventory) -> Self {
        Self {
            stock: stock_by_item(&inventory.rows),
            pending: pending_blueprints(inventory),
        }
    }

    pub(crate) fn get(&self, id: &str) -> Option<([u64; 2], [u64; 2])> {
        type Parents = std::sync::OnceLock<BTreeMap<&'static str, Option<&'static Definition>>>;
        static PARENTS: [Parents;2] = [const {Parents::new()};2];
        let parents = PARENTS[usize::from(crate::equipment_catalog::active().is_some())].get_or_init(|| {
                let mut parents = BTreeMap::new();
                for definition in prime_definitions() {
                    if definition.2.len() < 2 { continue; }
                    for &(part, _) in &definition.2 {
                        parents.entry(part).and_modify(|parent| *parent = None).or_insert(Some(definition));
                    }
                }
                parents
            });
        let aliases = crate::reward_aliases(id);
        let mut matches = std::iter::once(id).chain(aliases.iter().flatten().map(String::as_str))
            .filter_map(|variant| parents.get_key_value(variant));
        let (&part, definition) = matches.next()?;
        // Never attach a part to an arbitrary parent if the catalog disagrees.
        let definition = *definition.as_ref()?;
        if matches.any(|(_, other)| !other.is_some_and(|other| other.0 == definition.0)) {
            return None;
        }
        let mut amount = [0, 0];
        let mut set = [0_u64, 0_u64];
        for &(piece, required) in &definition.2 {
            let count = part_owned(piece, &self.stock, &self.pending);
            set[0] = set[0].saturating_add(count.min(required));
            set[1] = set[1].saturating_add(required);
            if piece == part {
                amount = [count, required];
            }
        }
        Some((amount, set))
    }
}

fn set_view(
    definition: &Definition,
    stock: &BTreeMap<&str, u64>,
    pending: &BTreeMap<String, u64>,
    equipment: Option<&BTreeMap<&str, u64>>,
    incomplete_only: bool,
) -> Option<PrimeSet> {
    let Definition(id, category, components, display_name) = definition;
    let mut complete = u64::MAX;
    let mut any_owned = false;
    let mut parts_owned = 0;
    let parts = components
        .iter()
        .map(|&(id, required)| {
            let owned = equipment
                .and_then(|counts| counts.get(id).copied())
                .unwrap_or_else(|| part_owned(id, stock, pending));
            any_owned |= owned > 0;
            parts_owned += usize::from(owned >= required);
            complete = complete.min(owned / required);
            Part {
                id,
                name: item_catalog::name(id),
                required: required.to_string(),
                owned: owned.to_string(),
            }
        })
        .collect();
    if !any_owned || (incomplete_only && (complete > 0 || parts_owned == 0)) {
        return None;
    }
    let metadata = item_catalog::presentation(id);
    let item_name = display_name.unwrap_or(metadata.name).to_owned();
    let EquipmentStatus { prime, vaulted, .. } = equipment_status(id);
    Some(PrimeSet {
        id,
        category,
        name: format!("Ensemble {item_name}"),
        prime,
        vaulted,
        parts_owned,
        parts_total: components.len(),
        quantity: complete.to_string(),
        image: metadata.image,
        fallback_image: metadata.fallback_image,
        parts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reward_progress_resolves_exact_prime_parts_and_does_not_count_mirrored_or_surplus_stock() {
        let barrel = "/Lotus/Types/Recipes/Weapons/WeaponParts/BratonPrimeBarrel";
        let alias = format!("{barrel}Blueprint");
        let receiver = "/Lotus/Types/Recipes/Weapons/WeaponParts/BratonPrimeReceiver";
        let rows = vec![
            ("Recipes".into(), alias.clone(), 2),
            ("MiscItems".into(), barrel.into(), 2),
            ("MiscItems".into(), receiver.into(), 1),
        ];
        let mut inventory = Inventory::default();
        inventory.rows = rows;
        let progress = RewardSetProgress::new(&inventory);
        assert_eq!(progress.get(&alias), Some(([2, 1], [2, 4])));
        assert_eq!(progress.get(crate::FORMA_BLUEPRINT), None);
        let empty_inventory = Inventory::default();
        let empty = RewardSetProgress::new(&empty_inventory);
        assert_eq!(empty.get(barrel), Some(([0, 1], [0, 4])));
    }

    #[test]
    fn mastery_parts_cover_standard_equipment_without_counting_raw_resources_or_blueprints() {
        let rhino = "/Lotus/Powersuits/Rhino/Rhino";
        let boltor = "/Lotus/Weapons/Tenno/Rifle/BoltoRifle";
        let snap = json!({
            "Recipes":[
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoBlueprint","ItemCount":1},
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoHelmetBlueprint","ItemCount":2},
                {"ItemType":"/Lotus/Types/Recipes/Weapons/BoltorBlueprint","ItemCount":1}
            ],
            "MiscItems":[
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoChassisComponent","ItemCount":1},
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeSystemsComponent","ItemCount":9},
                {"ItemType":"/Lotus/Types/Items/MiscItems/Neurode","ItemCount":9}
            ]
        });
        let path = std::env::temp_dir().join(format!(
            "wfhelper-standard-parts-{}-{}.json", std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, snap.to_string()).unwrap();
        let inventory = Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let counts = mastery_parts(&inventory, None);
        assert_eq!(counts[rhino].built, 1);
        assert!(!counts.contains_key(boltor));
    }

    #[test]
    fn roadmap_counts_only_built_or_immediately_craftable_components() {
        let rhino = "/Lotus/Powersuits/Rhino/Rhino";
        let prefix = "/Lotus/Types/Recipes/WarframeRecipes/Rhino";
        let material = "/Lotus/Types/Items/MiscItems/Ferrite";
        let chassis = format!("{prefix}ChassisComponent");
        let helmet = format!("{prefix}HelmetBlueprint");
        let systems = format!("{prefix}SystemsBlueprint");
        let lambeo = "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetHeadLambeo";
        let gem = "/Lotus/Types/Items/Gems/Solaris/SolarisCommonGemBCutItem";
        let gem_blueprint = "/Lotus/TestGemBlueprint";
        let mut snapshot = json!({
            "MiscItems": [{"ItemType": chassis, "ItemCount": 1}, {"ItemType": material, "ItemCount": 5}],
            "Recipes": [
                {"ItemType": helmet, "ItemCount": 1}, {"ItemType": systems, "ItemCount": 1},
                {"ItemType": gem_blueprint, "ItemCount": 1}
            ],
        });
        let path = std::env::temp_dir().join(format!(
            "wfhelper-roadmap-parts-{}-{}.json", std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos(),
        ));
        std::fs::write(&path, snapshot.to_string()).unwrap();
        let inventory = Inventory::load(&path, None).unwrap().unwrap();
        let book = wfhelper_rust::recipes::parse_recipe_export(&json!({
            (helmet.as_str()): {"resultType": format!("{prefix}HelmetComponent"), "ingredients": [{"ItemType": material, "ItemCount": 5}]},
            (systems): {"resultType": format!("{prefix}SystemsComponent"), "ingredients": [{"ItemType": material, "ItemCount": 6}]},
            (gem_blueprint): {"resultType": gem, "num": 10, "ingredients": [{"ItemType": material, "ItemCount": 1}]},
        })).unwrap();
        let counts = mastery_parts(&inventory, Some(&book));
        assert_eq!(counts[&rhino].built, 1);
        assert_eq!(counts[&rhino].collection_owned, 1);
        assert_eq!(counts[&rhino].craftable, Some(1));
        assert_eq!(counts[&rhino].total, 3);
        assert_eq!(mastery_parts(&inventory, None)[&rhino].craftable, None);
        assert!(!counts.contains_key("/Lotus/Weapons/Tenno/Rifle/BoltoRifle"));
        assert_eq!((counts[lambeo].total, counts[lambeo].craftable), (2, Some(0)));

        snapshot["PendingRecipes"] = json!([{"ItemType": helmet}]);
        std::fs::write(&path, snapshot.to_string()).unwrap();
        let inventory = Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let counts = mastery_parts(&inventory, Some(&book));
        assert_eq!(counts[&rhino].craftable, Some(0));
        assert_eq!(counts[&rhino].built, 1);
    }

    #[test]
    fn normal_amesha_parts_appear_only_in_mastery_from_a_real_snapshot() {
        let part =
            "/Lotus/Types/Recipes/ArchwingRecipes/SupportArchwing/SupportArchwingSystemsComponent";
        let root = "/Lotus/Powersuits/Archwing/SupportJetPack/SupportJetPack";
        let snapshot = json!({"MiscItems":[{"ItemType":part,"ItemCount":1}]});
        let name = std::env::temp_dir().join(format!(
            "wfhelper-amesha-{}-{}.json",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&name, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        let inventory = Inventory::load(&name, None).unwrap().unwrap();
        std::fs::remove_file(&name).unwrap();
        let rows = incomplete_sets(&inventory);
        let amesha = rows.iter().find(|row| row.id == root).unwrap();
        assert_eq!(amesha.quantity, "0");
        assert!(amesha
            .parts
            .iter()
            .any(|entry| entry.id == part && entry.owned == "1"));
        assert!(prime_sets(&inventory, &pending_blueprints(&inventory)).iter().all(|row| row.id != root));
    }

    #[test]
    fn mastery_catalog_includes_upstream_non_prime_overrides_and_uses_unranked_stock() {
        let names = MASTERY_DEFINITIONS
            .iter()
            .map(|set| set.0)
            .collect::<std::collections::BTreeSet<_>>();
        assert!(names.contains("/Lotus/Powersuits/Archwing/SupportJetPack/SupportJetPack"));
        assert!(names.contains("/WFHelper/Sets/DamagedNecramech"));
        assert!(names.contains("/Lotus/Types/Sentinels/SentinelPowersuits/PrismaShadePowerSuit"));
        assert!(names.len() >= 16);
        assert!(DEFINITIONS
            .iter()
            .all(|set| !set.0.ends_with("SupportJetPack")));

        let shade = "/Lotus/Types/Sentinels/SentinelPowersuits/PrismaShadePowerSuit";
        let burst = "/Lotus/Types/Sentinels/SentinelWeapons/PrismaBurstLaserPistol";
        let definition = MASTERY_DEFINITIONS
            .iter()
            .find(|set| set.0 == shade)
            .unwrap();
        let pending = BTreeMap::new();
        let stock = BTreeMap::new();
        let mixed = json!({"Sentinels":[{"ItemType":shade,"XP":0}],"SentinelWeapons":[
            {"ItemType":burst,"XP":500},{"ItemType":burst,"XP":0,"Rank":1},
            {"ItemType":burst,"XP":0,"ModularParts":["example"]}
        ]});
        let equipment = sellable_equipment(&mixed, [shade, burst]);
        let set = set_view(definition, &stock, &pending, Some(&equipment), true).unwrap();
        assert!(set
            .parts
            .iter()
            .any(|part| part.id == shade && part.owned == "1"));
        assert!(set
            .parts
            .iter()
            .any(|part| part.id == burst && part.owned == "0"));
        let complete =
            json!({"Sentinels":[{"ItemType":shade}],"SentinelWeapons":[{"ItemType":burst}]});
        assert!(set_view(
            definition,
            &stock,
            &pending,
            Some(&sellable_equipment(&complete, [shade, burst])),
            true
        )
        .is_none());
    }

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
        assert_eq!(
            set_view(rhino, &stock, &pending, None, false)
                .unwrap()
                .quantity,
            "1"
        );
        stock.remove(ids[1].as_str());
        assert_eq!(
            set_view(rhino, &stock, &pending, None, true)
                .unwrap()
                .quantity,
            "0"
        );
    }

    #[test]
    fn repeated_parts_divide_stock_and_variant_spellings_are_not_added() {
        const ROOT: &str = "/Lotus/Mock";
        const PART: &str = "/Lotus/Part";
        let definition = Definition(ROOT, "Primary", vec![(PART, 2), ("/Lotus/Other", 1)], None);
        let rows = [
            ("MiscItems".into(), PART.into(), 5),
            ("Recipes".into(), PART.into(), 5),
            ("Recipes".into(), "/Lotus/PartBlueprint".into(), 5),
            ("MiscItems".into(), "/Lotus/Other".into(), 9),
        ];
        let set = set_view(
            &definition,
            &stock_by_item(&rows),
            &BTreeMap::new(),
            None,
            false,
        )
        .unwrap();
        assert_eq!(set.parts[0].owned, "5");
        assert_eq!(set.quantity, "2");
    }

    #[test]
    fn mastery_incomplete_requires_a_complete_component_but_no_complete_set() {
        let definition = Definition(
            "/Lotus/Mock",
            "Primary",
            vec![("/Lotus/Part", 2), ("/Lotus/OtherBlueprint", 1)],
            None,
        );
        let mut stock = BTreeMap::from([("/Lotus/Part", 1)]);
        let pending = BTreeMap::new();
        assert!(set_view(&definition, &stock, &pending, None, true).is_none());
        assert!(set_view(&definition, &stock, &pending, None, false).is_some());
        stock.insert("/Lotus/OtherBlueprint", 1);
        let set = set_view(&definition, &stock, &pending, None, true).unwrap();
        assert_eq!((set.parts_owned, set.parts_total), (1, 2));
        let reserved = BTreeMap::from([("/Lotus/OtherBlueprint".into(), 1)]);
        assert!(set_view(&definition, &stock, &reserved, None, true).is_none());
        stock.insert("/Lotus/Part", 2);
        assert!(set_view(&definition, &stock, &pending, None, true).is_none());
    }
}
