use crate::{item_catalog, refresh_inventory, source_time, Library};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    sync::{LazyLock, Mutex},
};
use tauri::Manager;
use wfhelper_rust::{foundry, goal_file, mastery, recipes, Inventory};

#[derive(Serialize)]
pub struct Order {
    product_id: String,
    name: String,
    category: Option<&'static str>,
    deadline: Option<i64>,
    image: Option<String>,
    fallback_image: Option<String>,
}

#[derive(Serialize)]
pub struct Recipe {
    product_id: String,
    id: String,
    name: String,
    category: Option<&'static str>,
    output: String,
    credits: Option<String>,
    duration_seconds: Option<String>,
    blueprints: Option<String>,
    ready: Option<bool>,
    buildable_set: Option<bool>,
    materials: Vec<String>,
    material_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ingredients: Option<Vec<Ingredient>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_ingredient: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    owned: Option<String>,
    reusable: bool,
    image: Option<String>,
    fallback_image: Option<String>,
}

#[derive(Serialize)]
struct Ingredient {
    id: String,
    name: String,
    needed: String,
    available: Option<String>,
    blueprint_held: Option<bool>,
    image: Option<String>,
    fallback_image: Option<String>,
}

#[derive(Serialize)]
pub struct Line {
    id: String,
    name: String,
    kind: &'static str,
    needed: String,
    owned: String,
    missing: String,
    image: Option<String>,
    fallback_image: Option<String>,
}

#[derive(Serialize)]
pub struct Plan {
    credits: String,
    credit_balance: Option<String>,
    credit_missing: Option<String>,
    unknown_credit_builds: String,
    availability: Availability,
    duration: BuildDuration,
    lines: Vec<Line>,
    subcrafts: Vec<Subcraft>,
}

#[derive(Serialize)]
struct BuildDuration {
    seconds: Option<String>,
    unknown_builds: String,
}

fn cumulative_duration(
    book: &recipes::RecipeBook,
    goals: &recipes::Counts,
    subcrafts: &recipes::Counts,
) -> BuildDuration {
    let mut seconds = Some(0u64);
    let mut unknown_builds = 0u128;
    for (id, &count) in goals.iter().chain(subcrafts) {
        if let Some(duration) = book.get(id).and_then(|recipe| recipe.duration_seconds) {
            seconds = seconds.and_then(|total| total.checked_add(duration.checked_mul(count)?));
        } else {
            unknown_builds += u128::from(count);
        }
    }
    BuildDuration {
        seconds: seconds.map(|total| total.to_string()),
        unknown_builds: unknown_builds.to_string(),
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Availability {
    Available,
    Missing,
    UnconfirmedCredits,
}

fn availability(plan: &recipes::CraftPlan, credit_balance: Option<u64>) -> Availability {
    if !plan.has_required_items() || credit_balance.is_some_and(|balance| balance < plan.credits) {
        return Availability::Missing;
    }
    if plan.unknown_credit_builds > 0 || (plan.credits > 0 && credit_balance.is_none()) {
        return Availability::UnconfirmedCredits;
    }
    Availability::Available
}

#[derive(Serialize)]
struct Subcraft {
    id: String,
    name: String,
    count: String,
    duration_seconds: Option<String>,
}

#[derive(Serialize)]
pub struct Snapshot {
    source: Option<u64>,
    source_revision: Option<String>,
    orders: Vec<Order>,
    recipes: Vec<Recipe>,
    goals: Vec<Goal>,
    shopping: Option<Plan>,
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct Goal {
    id: String,
    name: String,
    count: String,
}

static FOUNDRY_CATEGORIES: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    include_str!("item_catalog/foundry-categories.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect()
});

fn foundry_category(id: &str) -> Option<&'static str> {
    if let Some(kind) = crate::equipment_catalog::active().and_then(|graph| graph.categories.get(id)) {
        return Some(kind.as_str());
    }
    let index = FOUNDRY_CATEGORIES
        .binary_search_by(|(candidate, _)| candidate.cmp(&id))
        .ok()?;
    Some(FOUNDRY_CATEGORIES[index].1)
}

pub(crate) fn catalog(library: &mut Library) -> Result<(), String> {
    if library.recipes.is_some() {
        return Ok(());
    }

    let cached = goal_file::recipe_cache_path()
        .map_or(Ok(None), |path| crate::catalog_apply::read_recipes(&path));
    match cached {
        Ok(Some((book, origin))) => {
            library.recipes = Some(book);
            library.public_catalog.origin = origin;
        }
        other => {
            if let Some(path) = goal_file::catalog_path() {
                library.recipes = goal_file::read_recipe_cache(&path)?;
                if library.recipes.is_some() {
                    library.public_catalog.origin = crate::catalog_apply::Origin::Manual;
                }
            }
            if library.recipes.is_none() {
                other?;
            }
        }
    }
    Ok(())
}

fn remember_recipes(library: &mut Library, bytes: &[u8]) -> Result<(), String> {
    crate::catalog_apply::save_recipes(library, bytes, crate::catalog_apply::Origin::Public)
}

fn goal_path() -> Result<std::path::PathBuf, String> {
    goal_file::default_path().ok_or_else(|| "Dossier d’objectifs indisponible".into())
}

pub(crate) fn craft_inventory(inventory: &Inventory) -> (recipes::Counts, recipes::Counts) {
    let mut stock = recipes::Counts::new();
    for (category, id, count) in &inventory.rows {
        if matches!(
            category.as_str(),
            "MiscItems"
                | "Recipes"
                | "Consumables"
                | "Suits"
                | "LongGuns"
                | "Pistols"
                | "Melee"
                | "Sentinels"
                | "SentinelWeapons"
                | "SpaceSuits"
                | "SpaceGuns"
                | "SpaceMelee"
                | "MechSuits"
                | "KubrowPets"
                | "MoaPets"
                | "Hoverboards"
                | "OperatorAmps"
        ) {
            let owned = stock.entry(id.clone()).or_default();
            *owned = (*owned).max(*count);
        }
    }
    let mut pending = recipes::Counts::new();
    for order in foundry::pending_orders(inventory.snapshot()) {
        *pending.entry(order.blueprint).or_default() += 1;
    }
    (stock, pending)
}

fn available_copies(
    book: &recipes::RecipeBook,
    stock: &recipes::Counts,
    pending: &recipes::Counts,
    id: &str,
) -> u64 {
    let held = stock.get(id).copied().unwrap_or_default();
    if book.get(id).is_some_and(|recipe| recipe.reusable) {
        return held;
    }
    held.saturating_sub(pending.get(id).copied().unwrap_or_default())
}

fn ready_for_direct_build(
    book: &recipes::RecipeBook,
    stock: &recipes::Counts,
    pending: &recipes::Counts,
    id: &str,
    recipe: &recipes::Recipe,
) -> bool {
    available_copies(book, stock, pending, id) > 0
        && recipe.ingredients.iter().all(|(item, needed)| {
            available_copies(book, stock, pending, item).saturating_sub(u64::from(item == id))
                >= *needed
        })
}

fn is_component(id: &str) -> bool {
    // The pinned item relationships distinguish loose components from full items.
    // A material used by an unrelated recipe does not make that item a loose part.
    static COMPONENTS: LazyLock<HashSet<String>> = LazyLock::new(|| {
        let rows: Vec<(String, Vec<(String, u64)>)> =
            serde_json::from_str(include_str!("item_catalog/mastery-component-counts.json"))
                .expect("catalogue des composants");
        rows.into_iter()
            .flat_map(|(_, parts)| parts.into_iter().map(|(id, _)| id))
            .collect()
    });
    COMPONENTS.contains(id)
}

type RecipesByProduct<'a> = BTreeMap<&'a str, Option<(&'a str, &'a recipes::Recipe)>>;

fn recipes_by_product(book: &recipes::RecipeBook) -> RecipesByProduct<'_> {
    let mut by_product = BTreeMap::new();
    for (blueprint, recipe) in book {
        by_product.entry(recipe.product.as_str())
            .and_modify(|previous| *previous = None)
            .or_insert(Some((blueprint.as_str(), recipe)));
    }
    by_product
}

const MISC_ITEMS: &str = "/Lotus/Types/Items/MiscItems/";

fn ingredient_recipe<'a>(
    by_product: &RecipesByProduct<'a>,
    id: &str,
) -> Option<(&'a str, &'a recipes::Recipe)> {
    if id.starts_with(MISC_ITEMS) || id.starts_with("/Lotus/Types/Items/Research/") {
        return None;
    }
    by_product.get(id).copied().flatten()
}

// Search keywords only, following Electron 06fa6897 collectRecipeMaterialNames.
// Neither the current stock nor the selected card layout limits the search.
fn material_search<'a>(recipe: &'a recipes::Recipe, by_product: &RecipesByProduct<'a>) -> (Vec<String>, Vec<String>) {
    fn visit<'a>(
        recipe: &'a recipes::Recipe,
        by_product: &RecipesByProduct<'a>,
        depth: usize,
        visited: &mut HashSet<&'a str>,
        ids: &mut HashSet<&'a str>,
    ) {
        if depth > 4 || !visited.insert(&recipe.product) {
            return;
        }
        for id in recipe.ingredients.keys() {
            ids.insert(id);
            if let Some((_, child)) = ingredient_recipe(by_product, id) {
                visit(child, by_product, depth + 1, visited, ids);
            }
        }
    }

    let mut ids = HashSet::new();
    visit(recipe, by_product, 0, &mut HashSet::new(), &mut ids);
    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort_unstable();
    let mut names = std::collections::BTreeSet::new();
    for &id in &ids {
        names.insert(item_catalog::name(id));
        if let Some(key) = id.strip_prefix(MISC_ITEMS).filter(|key| !key.contains('/')) {
            names.insert(key);
        }
    }
    (names.into_iter().map(str::to_owned).collect(), ids.into_iter().map(str::to_owned).collect())
}

struct CardIndex<'a> {
    used: HashSet<&'a str>,
    held: HashSet<&'a str>,
}

impl<'a> CardIndex<'a> {
    fn new(book: &'a recipes::RecipeBook, stock: &recipes::Counts, pending: &recipes::Counts) -> Self {
        Self {
            used: book.values().flat_map(|r| r.ingredients.keys().map(String::as_str)).collect(),
            held: book.iter().filter(|(id, _)| available_copies(book, stock, pending, id) > 0)
                .map(|(_, r)| r.product.as_str()).collect(),
        }
    }

    fn ingredients(&self, book: &recipes::RecipeBook, id: &str, stock: &recipes::Counts,
        pending: &recipes::Counts, known: bool) -> Vec<Ingredient> {
        book[id].ingredients.iter().map(|(item, needed)| {
            let metadata = item_catalog::presentation(item);
            Ingredient {
                id: item.clone(),
                name: metadata.name.into(),
                needed: needed.to_string(),
                available: known.then(|| available_copies(book, stock, pending, item)
                    .saturating_sub(u64::from(item == id)).to_string()),
                blueprint_held: known.then(|| self.held.contains(item.as_str())),
                image: metadata.image,
                fallback_image: metadata.fallback_image,
            }
        }).collect()
    }
}

fn buildable_sets<'a>(
    book: &'a recipes::RecipeBook,
    stock: &recipes::Counts,
    pending: &recipes::Counts,
) -> HashSet<&'a str> {
    book.iter()
        .filter(|(id, recipe)| {
            available_copies(book, stock, pending, id) > 0
                && !is_component(&recipe.product)
        })
        .filter(|(id, recipe)| {
            ready_for_direct_build(book, stock, pending, id, recipe)
                || recipes::plan_craft_chain(
                    book,
                    stock,
                    pending,
                    &recipes::Counts::from([((*id).clone(), 1)]),
                )
                .is_ok_and(|plan| plan.requirements.has_required_items())
        })
        .map(|(id, _)| id.as_str())
        .collect()
}

fn requirements(
    library: &Library,
    goals: &recipes::Counts,
    expand: bool,
) -> Result<recipes::CraftPlan, String> {
    let book = library
        .recipes
        .as_ref()
        .ok_or("Importe un catalogue de recettes.")?;
    if library.inventory.modified().is_none() {
        return Err("Ouvre un inventaire pour comparer les quantités.".into());
    }
    let (stock, pending) = craft_inventory(&library.inventory);
    if expand {
        Ok(recipes::plan_craft_chain(book, &stock, &pending, goals)?.requirements)
    } else {
        recipes::plan_crafts(book, &stock, &pending, goals)
    }
}

pub(crate) fn missing_for_goals(library: &mut Library) -> Result<recipes::Counts, String> {
    let goals = goal_file::load(&goal_path()?)?;
    if goals.is_empty() {
        return Ok(recipes::Counts::new());
    }
    catalog(library)?;
    let plan = requirements(library, &goals, true)?;
    Ok(missing_parts(plan))
}

fn missing_parts(plan: recipes::CraftPlan) -> recipes::Counts {
    plan.blueprints
        .into_iter()
        .chain(plan.ingredients)
        .filter_map(|(id, requirement)| {
            let missing = requirement.missing();
            (missing > 0).then_some((id, missing))
        })
        .collect()
}

pub(crate) fn missing_for_mastery(library: &Library) -> Result<recipes::Counts, String> {
    if library.inventory.modified().is_none() {
        return Err("Ouvre un inventaire pour comparer la maîtrise.".into());
    }
    let book = library
        .recipes
        .as_ref()
        .ok_or("Catalogue de recettes indisponible.")?;
    let masterable = crate::equipment_catalog::ids().collect();
    mastery_requirements(book, &library.inventory, &masterable)
}

fn mastery_requirements(
    book: &recipes::RecipeBook,
    inventory: &Inventory,
    masterable: &HashSet<&str>,
) -> Result<recipes::Counts, String> {
    let (mut stock, pending) = craft_inventory(inventory);
    let accounted_for: HashSet<_> = mastery::tracked(inventory.snapshot())
        .into_iter()
        .filter(|item| item.owned || matches!((item.mastery_rank, item.max_rank), (Some(rank), Some(max)) if rank >= max))
        .map(|item| item.item_type)
        .collect();
    let mut in_foundry = HashSet::new();
    for (blueprint, quantity) in &pending {
        if let Some(recipe) = book.get(blueprint) {
            in_foundry.insert(recipe.product.as_str());
            let held = stock.entry(recipe.product.clone()).or_default();
            *held = held.saturating_add(recipe.output.saturating_mul(*quantity));
        }
    }
    let mut targets = BTreeMap::<&str, &str>::new();
    for (id, recipe) in book {
        let product = recipe.product.as_str();
        if !masterable.contains(product)
            || accounted_for.contains(product)
            || in_foundry.contains(product)
        {
            continue;
        }
        let current = targets.entry(product).or_insert(id);
        if stock.get(id).copied().unwrap_or_default()
            > stock.get(*current).copied().unwrap_or_default()
        {
            *current = id;
        }
    }
    let goals = targets.into_values().map(|id| (id.to_owned(), 1)).collect();
    let plan = recipes::plan_craft_chain(book, &stock, &pending, &goals)?;
    Ok(missing_parts(plan.requirements))
}

pub(crate) fn load_mastery_recipes(library: &mut Library) -> Result<(), String> {
    catalog(library)?;
    if library.recipes.is_none() {
        remember_recipes(library, &public_recipe_bytes()?)?;
    }
    Ok(())
}

pub(crate) fn public_recipe_bytes() -> Result<Vec<u8>, String> {
    crate::fetch_bytes(
        &format!("{}/ExportRecipes.json", crate::BROWSE_EXPORT),
        goal_file::RECIPE_LIMIT,
    )
}

#[tauri::command]
pub(crate) async fn load_foundry_catalog(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::catalog_apply::select_public(&app))
        .await.map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn yareli_set_uses_owned_blueprints_to_complete_its_recipe_chain() {
        // Scenario from v2.1.1 e2e/foundry-warframe-set-chain.spec.ts, with pinned recipe data.
        let fixture = serde_json::from_str(include_str!("fixtures/yareli-foundry-recipes.json")).unwrap();
        let book = recipes::parse_recipe_export(&fixture).unwrap();
        let parent = "/Lotus/Types/Recipes/WarframeRecipes/YareliBlueprint";
        let part = "/Lotus/Types/Recipes/WarframeRecipes/YareliChassisBlueprint";
        let mut stock = recipes::Counts::new();
        for id in book.keys() {
            stock.insert(id.clone(), 1);
        }
        for recipe in book.values() {
            for (ingredient, count) in &recipe.ingredients {
                if !book.values().any(|entry| &entry.product == ingredient) {
                    *stock.entry(ingredient.clone()).or_default() += count;
                }
            }
        }
        let clean = recipes::Counts::new();
        assert!(!ready_for_direct_build(&book, &stock, &clean, parent, &book[parent]));
        assert_eq!(buildable_sets(&book, &stock, &clean), HashSet::from([parent]));
        let reserved = recipes::Counts::from([(part.into(), 1)]);
        let chassis = |pending: &recipes::Counts, known| {
            CardIndex::new(&book, &stock, pending)
                .ingredients(&book, parent, &stock, pending, known)
                .into_iter().find(|row| row.id == book[part].product).unwrap()
        };
        assert_eq!(chassis(&clean, true).available.as_deref(), Some("0"));
        assert_eq!(chassis(&clean, true).blueprint_held, Some(true));
        assert_eq!(chassis(&reserved, true).blueprint_held, Some(false));
        assert_eq!(chassis(&clean, false).available, None);
        assert!(buildable_sets(&book, &stock, &reserved).is_empty());
        stock.remove(part);
        assert!(buildable_sets(&book, &stock, &clean).is_empty());
        stock.insert(book[part].product.clone(), 1);
        assert_eq!(buildable_sets(&book, &stock, &clean), HashSet::from([parent]));
    }

    #[test]
    fn yareli_material_search_matches_the_chassis_and_the_buildable_parent() {
        let fixture = serde_json::from_str(include_str!("fixtures/yareli-foundry-recipes.json")).unwrap();
        let book = recipes::parse_recipe_export(&fixture).unwrap();
        let parent = "/Lotus/Types/Recipes/WarframeRecipes/YareliBlueprint";
        let chassis = "/Lotus/Types/Recipes/WarframeRecipes/YareliChassisBlueprint";
        let tellurium = "/Lotus/Types/Items/MiscItems/Tellurium";
        let index = recipes_by_product(&book);
        let goals = recipes::Counts::from([(parent.into(), 1)]);
        let empty = recipes::Counts::new();
        let plan = recipes::plan_craft_chain(&book, &empty, &empty, &goals).unwrap();
        let mut stock: recipes::Counts = plan.requirements.ingredients.iter()
            .map(|(id, amount)| (id.clone(), amount.needed)).collect();
        stock.extend(book.keys().map(|id| (id.clone(), 1)));
        let sets = buildable_sets(&book, &stock, &empty);
        for query in ["Tellurium", "Tellure"] {
            let matches: Vec<_> = book.iter().filter(|(_, recipe)| {
                material_search(recipe, &index).0.iter().any(|name| name == query)
            }).map(|(id, _)| id.as_str()).collect();
            assert_eq!(matches, [parent, chassis], "{query}");
            assert_eq!(matches.into_iter().filter(|id| sets.contains(id)).collect::<Vec<_>>(), [parent]);
        }
        assert_eq!(book[parent].credits, 25_000);
        assert_eq!(plan.requirements.credits, 70_000);
        assert_eq!(plan.requirements.ingredients[tellurium].needed, 2);
        assert!(!book[parent].ingredients.contains_key(tellurium));
    }

    #[test]
    fn material_search_limits_depth_and_skips_cycles_leaf_recipes_and_ambiguous_products() {
        let book = recipes::parse_recipe_export(&json!({
            "RootBp":{"resultType":"Root","ingredients":[{"ItemType":"Part"},{"ItemType":"Shared"},
                {"ItemType":"/Lotus/Types/Items/MiscItems/Ore"},{"ItemType":"/Lotus/Types/Items/Research/Sample"},
                {"ItemType":"Ambiguous"}]},
            "PartBp":{"resultType":"Part","ingredients":[{"ItemType":"Shared"},{"ItemType":"Root"},{"ItemType":"B"}]},
            "BBp":{"resultType":"B","ingredients":[{"ItemType":"C"}]},
            "CBp":{"resultType":"C","ingredients":[{"ItemType":"D"}]},
            "DBp":{"resultType":"D","ingredients":[{"ItemType":"LastVisible"}]},
            "EBp":{"resultType":"LastVisible","ingredients":[{"ItemType":"TooDeep"}]},
            "OreBp":{"resultType":"/Lotus/Types/Items/MiscItems/Ore","ingredients":[{"ItemType":"OreChild"}]},
            "SampleBp":{"resultType":"/Lotus/Types/Items/Research/Sample","ingredients":[{"ItemType":"SampleChild"}]},
            "Choice1":{"resultType":"Ambiguous","ingredients":[{"ItemType":"FirstChoice"}]},
            "Choice2":{"resultType":"Ambiguous","ingredients":[{"ItemType":"SecondChoice"}]}
        })).unwrap();
        let (names, ids) = material_search(&book["RootBp"], &recipes_by_product(&book));
        assert!(ids.iter().any(|id| id == "LastVisible"));
        assert_eq!(names.iter().filter(|name| *name == "Shared").count(), 1);
        assert!(names.iter().any(|name| name == "LastVisible"));
        assert!(!names.iter().any(|name| matches!(name.as_str(),
            "TooDeep" | "OreChild" | "SampleChild" | "FirstChoice" | "SecondChoice")));
    }

    #[test]
    fn contextual_recipe_tree_matches_exact_ids_and_preserves_blueprint_and_batches() {
        let book = recipes::parse_recipe_export(&json!({
            "/Lotus/FinalBp": {"resultType": "/Lotus/Final", "buildPrice": 1000, "num": 10, "ingredients": [
                {"ItemType": "/Lotus/Part", "ItemCount": 3},
                {"ItemType": "/Lotus/Types/Items/MiscItems/Resource", "ItemCount": 4}
            ]},
            "/Lotus/PartBp": {"resultType": "/Lotus/Part", "num": 2, "consumeOnUse": false, "ingredients": [
                {"ItemType": "/Lotus/Ore", "ItemCount": 2},
                {"ItemType": "/Lotus/Final"},
                {"ItemType": "/Lotus/Ambiguous"}
            ]},
            "/Lotus/ResourceBp": {"resultType": "/Lotus/Types/Items/MiscItems/Resource", "ingredients": []},
            "/Lotus/ConsumerBp": {"resultType": "/Lotus/Consumer", "ingredients": [{"ItemType": "/Lotus/Final"}]},
            "/Lotus/OtherConsumerBp": {"resultType": "/Lotus/OtherConsumer", "ingredients": [{"ItemType": "/Lotus/final"}]},
            "/Lotus/AmbiguousA": {"resultType": "/Lotus/Ambiguous", "ingredients": []},
            "/Lotus/AmbiguousB": {"resultType": "/Lotus/Ambiguous", "ingredients": []}
        })).unwrap();
        let stock = recipes::Counts::from([
            ("/Lotus/FinalBp".into(), 1), ("/Lotus/PartBp".into(), 1), ("/Lotus/Ore".into(), 2),
        ]);
        let pending = recipes::Counts::from([("/Lotus/FinalBp".into(), 1), ("/Lotus/PartBp".into(), 1)]);
        let from_product = contextual_recipe_tree(&book, &stock, &pending, "/Lotus/Final", 1).unwrap().unwrap();
        let from_blueprint = contextual_recipe_tree(&book, &stock, &pending, "/Lotus/FinalBp", 1).unwrap().unwrap();
        assert!(!from_product.requested_is_blueprint);
        assert!(from_blueprint.requested_is_blueprint);
        assert_eq!(
            from_product.used_for.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(),
            ["/Lotus/Consumer", "/Lotus/Part"],
        );
        assert_eq!(from_blueprint.used_for.len(), 2);
        let root = from_blueprint.root;
        assert_eq!((root.id.as_str(), root.output.as_deref()), ("/Lotus/Final", Some("10")));
        assert_eq!((root.children[0].is_blueprint, root.children[0].owned.as_str()), (true, "0"));
        let part = &root.children[1];
        assert_eq!((part.needed.as_str(), part.children[0].needed.as_str(), part.children[0].owned.as_str()), ("3", "1", "1"));
        let ore = part.children.iter().find(|child| child.id == "/Lotus/Ore").unwrap();
        assert_eq!((ore.needed.as_str(), ore.owned.as_str(), ore.missing.as_str()), ("4", "2", "2"));
        let cycle = part.children.iter().find(|child| child.id == "/Lotus/Final").unwrap();
        assert!(cycle.children.is_empty());
        assert!(cycle.truncated);
        assert!(root.children[2].children.is_empty());
        assert_eq!(root.children[0].recipe_product_id.as_deref(), Some("/Lotus/Final"));
        assert_eq!(cycle.recipe_product_id.as_deref(), Some("/Lotus/Final"));
        assert_eq!(root.children[2].recipe_product_id.as_deref(), Some("/Lotus/Types/Items/MiscItems/Resource"));
        assert!(ore.recipe_product_id.is_none());
        let ambiguous = part.children.iter().find(|child| child.id == "/Lotus/Ambiguous").unwrap();
        assert!(ambiguous.recipe_product_id.is_none());
        let expanded = contextual_recipe_tree(&book, &stock, &pending, "/Lotus/Part", 3).unwrap().unwrap();
        assert_eq!(expanded.root.needed, "3");
        assert!(expanded.root.children.iter().any(|child| child.id == "/Lotus/Ore" && child.needed == "4"));
        assert!(contextual_recipe_tree(&book, &stock, &pending, "/Lotus/Ambiguous", 1).unwrap().is_none());
        assert!(contextual_recipe_tree(&book, &stock, &pending, "/Lotus/final", 1).unwrap().is_none());
    }

    #[test]
    fn syndicate_recipe_ownership_uses_the_same_stock_and_foundry_preference_as_rank_costs() {
        let book = recipes::parse_recipe_export(&json!({
            "/Lotus/FinalBp": {"resultType": "/Lotus/Final", "ingredients": [
                {"ItemType": "/Lotus/Gear", "ItemCount": 2},
                {"ItemType": "/Lotus/Resource", "ItemCount": 3},
                {"ItemType": "/Lotus/ReusableBp"}
            ]},
            "/Lotus/ReusableBp": {"resultType": "/Lotus/Reusable", "consumeOnUse": false, "ingredients": []}
        })).unwrap();
        let inventory = json!({
            "Recipes": [
                {"ItemType": "/Lotus/FinalBp", "ItemCount": 1},
                {"ItemType": "/Lotus/ReusableBp", "ItemCount": 1},
                {"ItemType": "/Lotus/Resource", "ItemCount": 1}
            ],
            "MiscItems": [{"ItemType": "/Lotus/Resource", "ItemCount": 2}],
            "SpecialItems": [{"ItemType": "/Lotus/Gear", "ItemCount": 99}],
            "PendingRecipes": [{"ItemType": "/Lotus/FinalBp"}, {"ItemType": "/Lotus/ReusableBp"}]
        });
        for (exclude, blueprint_owned) in [(true, "0"), (false, "1")] {
            let stock = syndicate_recipe_stock(&inventory, &book, exclude);
            let tree = contextual_recipe_tree(&book, &stock, &recipes::Counts::new(), "/Lotus/Final", 1)
                .unwrap().unwrap();
            let owned = |id| tree.root.children.iter().find(|child| child.id == id).unwrap().owned.as_str();
            assert_eq!(owned("/Lotus/FinalBp"), blueprint_owned);
            assert_eq!(owned("/Lotus/ReusableBp"), "1");
            assert_eq!(owned("/Lotus/Resource"), "3");
            assert_eq!(owned("/Lotus/Gear"), "1");
        }
    }

    #[test]
    fn cumulative_duration_counts_each_run_and_keeps_unknown_or_overflow_distinct() {
        let book = recipes::parse_recipe_export(&json!({
            "/Final": {"resultType": "/Item", "buildTime": 120, "ingredients": []},
            "/Part": {"resultType": "/Component", "buildTime": 10, "ingredients": []},
            "/Unknown": {"resultType": "/UnknownItem", "ingredients": []},
            "/Instant": {"resultType": "/InstantItem", "buildTime": 0, "ingredients": []}
        })).unwrap();
        let goals = recipes::Counts::from([("/Final".into(), 2), ("/Instant".into(), 1)]);
        let subcrafts = recipes::Counts::from([("/Part".into(), 3), ("/Unknown".into(), 2)]);
        let duration = cumulative_duration(&book, &goals, &subcrafts);
        assert_eq!(duration.seconds.as_deref(), Some("270"));
        assert_eq!(duration.unknown_builds, "2");
        let overflow = recipes::Counts::from([("/Final".into(), u64::MAX)]);
        assert!(cumulative_duration(&book, &overflow, &recipes::Counts::new()).seconds.is_none());
    }

    #[test]
    fn availability_uses_shared_stock_and_leaves_unknown_credits_unconfirmed() {
        let book = recipes::parse_recipe_export(&json!({
            "/FinalBp": {"resultType": "/Final", "buildPrice": 100, "ingredients": [
                {"ItemType": "/Part"}, {"ItemType": "/Ore"}
            ]},
            "/PartBp": {"resultType": "/Part", "buildPrice": 50, "ingredients": [
                {"ItemType": "/Ore"}
            ]}
        })).unwrap();
        let mut stock = recipes::Counts::from([
            ("/FinalBp".into(), 1),
            ("/PartBp".into(), 1),
            ("/Ore".into(), 1),
        ]);
        let goals = recipes::Counts::from([("/FinalBp".into(), 1)]);
        let evaluate = |stock: &recipes::Counts| {
            recipes::plan_craft_chain(&book, stock, &recipes::Counts::new(), &goals)
                .unwrap()
                .requirements
        };

        assert_eq!(availability(&evaluate(&stock), Some(150)), Availability::Missing);
        stock.insert("/Ore".into(), 2);
        let mut plan = evaluate(&stock);
        assert_eq!(availability(&plan, Some(149)), Availability::Missing);
        assert_eq!(availability(&plan, None), Availability::UnconfirmedCredits);
        assert_eq!(availability(&plan, Some(150)), Availability::Available);
        plan.unknown_credit_builds = 1;
        assert_eq!(availability(&plan, Some(150)), Availability::UnconfirmedCredits);
    }


    #[test]
    fn foundry_categories_follow_the_exact_item_and_keep_modular_components_separate() {
        let rhino = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisBlueprint";
        let chassis = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisComponent";
        let lex = "/Lotus/Weapons/Tenno/Pistols/PrimeLex/PrimeLex";
        let amp = "/Lotus/Weapons/Corpus/OperatorAmplifiers/Set1/Barrel/CorpAmpSet1BarrelPartC";
        let moa = "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetEngineArcotek";
        assert_eq!(foundry_category(chassis), Some("Warframe"));
        assert_eq!(foundry_category(rhino), Some("Warframe"));
        assert_eq!(foundry_category(lex), Some("Secondary"));
        assert_eq!(foundry_category(amp), Some("Modular"));
        assert_eq!(foundry_category(moa), Some("Modular"));
        assert_eq!(foundry_category(&lex.to_ascii_lowercase()), None);
        assert_eq!(foundry_category("/Unknown/PrimeLex"), None);
    }
    #[test]
    fn direct_readiness_respects_pending_and_reusable_blueprints() {
        let book = recipes::parse_recipe_export(&json!({
            "/Bp": {"resultType": "/Product", "ingredients": [{"ItemType": "/Material", "ItemCount": 2}]},
            "/Reusable": {"resultType": "/Other", "consumeOnUse": false, "ingredients": [{"ItemType": "/Material", "ItemCount": 2}]}
        })).unwrap();
        let stock = recipes::Counts::from([
            ("/Bp".into(), 1),
            ("/Reusable".into(), 1),
            ("/Material".into(), 2),
        ]);
        let pending = recipes::Counts::from([("/Bp".into(), 1), ("/Reusable".into(), 1)]);
        assert_eq!(available_copies(&book, &stock, &pending, "/Bp"), 0);
        assert!(!ready_for_direct_build(
            &book,
            &stock,
            &pending,
            "/Bp",
            &book["/Bp"]
        ));
        assert!(ready_for_direct_build(
            &book,
            &stock,
            &pending,
            "/Reusable",
            &book["/Reusable"]
        ));
    }

    #[test]
    fn mastery_needs_count_shared_parts_but_exclude_finished_and_pending_gear() {
        let mastered = "/Lotus/Weapons/Tenno/LongGuns/Mastered";
        let book = recipes::parse_recipe_export(&json!({
            "/BpMastered": {"resultType": mastered, "ingredients": [{"ItemType": "/Unneeded"}]},
            "/BpPending": {"resultType": "/Pending", "ingredients": [{"ItemType": "/Unneeded"}]},
            "/BpA": {"resultType": "/A", "ingredients": [{"ItemType": "/Part", "ItemCount": 2}]},
            "/BpB": {"resultType": "/B", "ingredients": [{"ItemType": "/Part", "ItemCount": 2}]},
            "/BpPart": {"resultType": "/Part", "ingredients": []}
        }))
        .unwrap();
        let path = std::env::temp_dir().join(format!(
            "wfhelper-mastery-{}-{}.json",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(
            &path,
            json!({
                "XPInfo": [{"ItemType": mastered, "XP": 450000}],
                "PendingRecipes": [{"ItemType": "/BpPending"}, {"ItemType": "/BpPart"}],
                "MiscItems": [{"ItemType": "/Part", "ItemCount": 1}]
            })
            .to_string(),
        )
        .unwrap();
        let inventory = Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let missing = mastery_requirements(
            &book,
            &inventory,
            &HashSet::from([mastered, "/Pending", "/A", "/B"]),
        )
        .unwrap();
        assert_eq!(
            missing,
            recipes::Counts::from([
                ("/BpA".into(), 1),
                ("/BpB".into(), 1),
                ("/BpPart".into(), 2)
            ])
        );
    }
}

fn plan(library: &Library, goals: &recipes::Counts, expand: bool) -> Result<Plan, String> {
    let book = library
        .recipes
        .as_ref()
        .ok_or("Importe un catalogue de recettes.")?;
    let (plan, subcrafts, duration) = if expand {
        if library.inventory.modified().is_none() {
            return Err("Ouvre un inventaire pour comparer les quantités.".into());
        }
        let (stock, pending) = craft_inventory(&library.inventory);
        let chain = recipes::plan_craft_chain(book, &stock, &pending, goals)?;
        let duration = cumulative_duration(book, goals, &chain.subcrafts);
        let subcrafts = chain
            .subcrafts
            .into_iter()
            .map(|(id, count)| {
                let name = book.get(&id).map_or_else(
                    || item_catalog::name(&id),
                    |recipe| item_catalog::name(&recipe.product),
                );
                Subcraft {
                    name: name.into(),
                    duration_seconds: book
                        .get(&id)
                        .and_then(|recipe| recipe.duration_seconds)
                        .map(|seconds| seconds.to_string()),
                    id,
                    count: count.to_string(),
                }
            })
            .collect();
        (chain.requirements, subcrafts, duration)
    } else {
        (
            requirements(library, goals, false)?,
            Vec::new(),
            cumulative_duration(book, goals, &recipes::Counts::new()),
        )
    };
    let balance = library.inventory.snapshot()["RegularCredits"].as_u64();
    let availability = availability(&plan, balance);
    let mut lines: Vec<_> = [("Schéma", plan.blueprints), ("Composant", plan.ingredients)]
        .into_iter()
        .flat_map(|(kind, items)| {
            items.into_iter().map(move |(id, item)| {
                let metadata = item_catalog::presentation(&id);
                Line {
                    name: metadata.name.into(),
                    kind,
                    needed: item.needed.to_string(),
                    owned: item.owned.to_string(),
                    missing: item.missing().to_string(),
                    image: metadata.image,
                    fallback_image: metadata.fallback_image,
                    id,
                }
            })
        })
        .collect();
    lines.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Plan {
        credits: plan.credits.to_string(),
        credit_balance: balance.map(|quantity| quantity.to_string()),
        credit_missing: balance.map(|quantity| plan.credits.saturating_sub(quantity).to_string()),
        unknown_credit_builds: plan.unknown_credit_builds.to_string(),
        availability,
        duration,
        lines,
        subcrafts,
    })
}

async fn with_library<T: Send + 'static>(
    app: tauri::AppHandle,
    task: impl FnOnce(&mut Library) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        task(&mut library)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn foundry_snapshot(
    app: tauri::AppHandle,
    include_buildable_sets: Option<bool>,
    include_ingredients: Option<bool>,
) -> Result<Snapshot, String> {
    with_library(app, move |library| {
        let mut warnings = Vec::new();
        if let Err(error) = refresh_inventory(library) {
            warnings.push(format!("Inventaire local indisponible · {error}"));
        }
        if let Err(error) = catalog(library) {
            warnings.push(format!("Catalogue indisponible · {error}"));
        }
        let mut shopping = None;
        let goals = match goal_path().and_then(|path| goal_file::load(&path)) {
            Ok(goals) => {
                if !goals.is_empty() {
                    match plan(library, &goals, true) {
                        Ok(value) => shopping = Some(value),
                        Err(error) => warnings.push(error),
                    }
                }
                goals
                    .into_iter()
                    .map(|(id, count)| {
                        let name = library
                            .recipes
                            .as_ref()
                            .and_then(|book| book.get(&id))
                            .map_or_else(
                                || item_catalog::name(&id),
                                |recipe| item_catalog::name(&recipe.product),
                            )
                            .into();
                        Goal {
                            id,
                            name,
                            count: count.to_string(),
                        }
                    })
                    .collect()
            }
            Err(error) => {
                warnings.push(error);
                Vec::new()
            }
        };
        let orders = foundry::pending_orders(library.inventory.snapshot())
            .into_iter()
            .map(|order| {
                let id = library
                    .recipes
                    .as_ref()
                    .and_then(|book| book.get(&order.blueprint))
                    .map_or(order.blueprint.as_str(), |recipe| recipe.product.as_str());
                let metadata = item_catalog::presentation(id);
                Order {
                    product_id: id.into(),
                    name: metadata.name.into(),
                    category: foundry_category(id),
                    deadline: order.deadline_ms,
                    image: metadata.image,
                    fallback_image: metadata.fallback_image,
                }
            })
            .collect();
        let known_stock = library.inventory.modified().is_some();
        let (stock, pending) = craft_inventory(&library.inventory);
        let sets = library
            .recipes
            .as_ref()
            .filter(|_| known_stock && include_buildable_sets == Some(true))
            .map(|book| buildable_sets(book, &stock, &pending));
        let cards = library.recipes.as_ref().filter(|_| include_ingredients == Some(true))
            .map(|book| CardIndex::new(book, &stock, &pending));
        let by_product = library.recipes.as_ref().map(recipes_by_product).unwrap_or_default();
        let recipes = library
            .recipes
            .as_ref()
            .into_iter()
            .flat_map(|book| book.iter().map(move |(id, recipe)| (book, id, recipe)))
            .map(|(book, id, recipe)| {
                let held = available_copies(book, &stock, &pending, id);
                let (materials, material_ids) = material_search(recipe, &by_product);
                let metadata = item_catalog::presentation(&recipe.product);
                Recipe {
                    product_id: recipe.product.clone(),
                    id: id.clone(),
                    name: metadata.name.into(),
                    category: foundry_category(&recipe.product),
                    output: recipe.output.to_string(),
                    credits: recipe.credits_known.then(|| recipe.credits.to_string()),
                    duration_seconds: recipe.duration_seconds.map(|seconds| seconds.to_string()),
                    blueprints: known_stock.then(|| held.to_string()),
                    ready: known_stock
                        .then(|| ready_for_direct_build(book, &stock, &pending, id, recipe)),
                    buildable_set: sets.as_ref().map(|ids| ids.contains(id.as_str())),
                    materials,
                    material_ids,
                    ingredients: cards.as_ref().map(|index| index.ingredients(book, id, &stock, &pending, known_stock)),
                    owned: (cards.is_some() && known_stock).then(|| available_copies(book, &stock, &pending, &recipe.product).to_string()),
                    is_ingredient: cards.as_ref().map(|index| index.used.contains(recipe.product.as_str()) && !is_component(&recipe.product)),
                    reusable: recipe.reusable,
                    image: metadata.image,
                    fallback_image: metadata.fallback_image,
                }
            })
            .collect();
        Ok(Snapshot {
            source: source_time(&library.inventory),
            source_revision: library.inventory.revision(),
            orders,
            recipes,
            goals,
            shopping,
            warnings,
        })
    })
    .await
}

#[tauri::command]
pub async fn import_recipes(app: tauri::AppHandle, json: String) -> Result<(), String> {
    with_library(app.clone(), move |library| {
        crate::catalog_apply::save_recipes(library, json.as_bytes(), crate::catalog_apply::Origin::Manual)
    }).await?;
    crate::catalog_apply::notify(&app);
    Ok(())
}

#[tauri::command]
pub async fn change_goal(app: tauri::AppHandle, id: String, add: bool) -> Result<(), String> {
    with_library(app, move |library| {
        if add
            && !library
                .recipes
                .as_ref()
                .is_some_and(|book| book.contains_key(&id))
        {
            return Err("Recette absente du catalogue.".into());
        }
        let path = goal_path()?;
        let previous = goal_file::load(&path)?;
        let mut next = previous.clone();
        let count = next.get(&id).copied().unwrap_or_default();
        if add {
            next.insert(
                id,
                count.checked_add(1).ok_or("Quantité maximale atteinte.")?,
            );
        } else if count > 1 {
            next.insert(id, count - 1);
        } else {
            next.remove(&id);
        }
        if next != previous {
            goal_file::replace(&path, &previous, &next)?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn recipe_plan(
    app: tauri::AppHandle,
    id: String,
    expand: Option<bool>,
) -> Result<Plan, String> {
    with_library(app, move |library| {
        plan(
            library,
            &recipes::Counts::from([(id, 1)]),
            expand.unwrap_or(false),
        )
    })
    .await
}

#[derive(Serialize)]
pub(crate) struct ItemRecipeTree {
    requested_is_blueprint: bool,
    root: RecipeNode,
    used_for: Vec<RecipeConsumer>,
}

#[derive(Serialize)]
struct RecipeConsumer {
    id: String,
    name: String,
    image: Option<String>,
    fallback_image: Option<String>,
}

#[derive(Serialize)]
struct RecipeNode {
    id: String,
    name: String,
    image: Option<String>,
    fallback_image: Option<String>,
    needed: String,
    owned: String,
    missing: String,
    is_blueprint: bool,
    reusable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    recipe_product_id: Option<String>,
    output: Option<String>,
    credits: Option<String>,
    seconds: Option<String>,
    truncated: bool,
    children: Vec<RecipeNode>,
}

const RECIPE_TREE_DEPTH: usize = 5;
const RECIPE_TREE_NODES: usize = 512;

struct RecipeTreeBuilder<'a> {
    book: &'a recipes::RecipeBook,
    by_product: RecipesByProduct<'a>,
    stock: &'a recipes::Counts,
    pending: &'a recipes::Counts,
    remaining: usize,
}

fn contextual_recipe_tree(
    book: &recipes::RecipeBook,
    stock: &recipes::Counts,
    pending: &recipes::Counts,
    id: &str,
    quantity: u64,
) -> Result<Option<ItemRecipeTree>, String> {
    let by_product = recipes_by_product(book);
    let mut tree = RecipeTreeBuilder { book, by_product, stock, pending, remaining: RECIPE_TREE_NODES };
    let Some(recipe) = tree.resolve_exact(id) else {
        return Ok(None);
    };
    let product = &recipe.1.product;
    let mut consumers = HashSet::new();
    let mut used_for: Vec<_> = book.values()
        .filter(|candidate| candidate.product != *product && candidate.ingredients.contains_key(product))
        .filter(|candidate| consumers.insert(candidate.product.as_str()))
        .map(|candidate| {
            let metadata = item_catalog::presentation(&candidate.product);
            RecipeConsumer { id: candidate.product.clone(), name: metadata.name.into(),
                image: metadata.image, fallback_image: metadata.fallback_image }
        })
        .collect();
    used_for.sort_unstable_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(Some(ItemRecipeTree {
        requested_is_blueprint: book.contains_key(id),
        root: tree.node(product, quantity, Some(recipe), false, &mut Vec::new())?,
        used_for,
    }))
}

impl<'a> RecipeTreeBuilder<'a> {
    fn resolve_exact(&self, id: &str) -> Option<(&'a str, &'a recipes::Recipe)> {
        self.book.get_key_value(id).map(|(blueprint, recipe)| (blueprint.as_str(), recipe))
            .or_else(|| self.by_product.get(id).copied().flatten())
    }

    fn node(
        &mut self,
        id: &'a str,
        needed: u64,
        recipe: Option<(&'a str, &'a recipes::Recipe)>,
        is_blueprint: bool,
        ancestors: &mut Vec<&'a str>,
    ) -> Result<RecipeNode, String> {
        self.remaining = self.remaining.checked_sub(1).ok_or("Arbre de fabrication trop volumineux.")?;
        let owned = available_copies(self.book, self.stock, self.pending, id);
        let metadata = item_catalog::presentation(id);
        let mut node = RecipeNode {
            id: id.into(), name: metadata.name.into(), image: metadata.image,
            fallback_image: metadata.fallback_image, needed: needed.to_string(), owned: owned.to_string(),
            missing: needed.saturating_sub(owned).to_string(), is_blueprint,
            reusable: is_blueprint && self.book.get(id).is_some_and(|recipe| recipe.reusable),
            recipe_product_id: self.resolve_exact(id).map(|(_, recipe)| recipe.product.clone()),
            output: None, credits: None, seconds: None, truncated: false, children: Vec::new(),
        };
        let Some((blueprint, recipe)) = recipe else { return Ok(node); };
        node.output = Some(recipe.output.to_string());
        node.credits = recipe.credits_known.then(|| recipe.credits.to_string());
        node.seconds = recipe.duration_seconds.map(|seconds| seconds.to_string());
        if ancestors.len() >= RECIPE_TREE_DEPTH || ancestors.contains(&id) {
            node.truncated = true;
            return Ok(node);
        }
        ancestors.push(id);
        let builds = needed.div_ceil(recipe.output.max(1)).max(1);
        if blueprint != id && !ancestors.contains(&blueprint) {
            node.children.push(self.node(
                blueprint, if recipe.reusable { 1 } else { builds }, None, true, ancestors,
            )?);
        }
        for (ingredient, &quantity) in &recipe.ingredients {
            let subrecipe = ingredient_recipe(&self.by_product, ingredient);
            let count = quantity.checked_mul(builds).ok_or("Quantité de composants trop élevée.")?;
            node.children.push(self.node(ingredient, count, subrecipe, false, ancestors)?);
        }
        ancestors.pop();
        Ok(node)
    }
}

#[tauri::command]
pub(crate) async fn item_recipe_tree(
    app: tauri::AppHandle,
    item_id: String,
    quantity: Option<String>,
    exclude_pending: Option<bool>,
    expected_inventory_revision: Option<String>,
) -> Result<Option<ItemRecipeTree>, String> {
    if item_id.len() > 768 || !item_id.starts_with("/Lotus/") || item_id.chars().any(char::is_control) {
        return Err("Identifiant de recette invalide.".into());
    }
    let quantity = quantity.as_deref().unwrap_or("1").parse::<u64>()
        .ok().filter(|value| *value > 0).ok_or("Quantité de recette invalide.")?;
    let catalogue_needed = with_library(app.clone(), |library| {
        catalog(library)?;
        Ok(library.recipes.is_none())
    }).await?;
    let downloaded = if catalogue_needed {
        Some(tauri::async_runtime::spawn_blocking(public_recipe_bytes)
            .await
            .map_err(|error| error.to_string())??)
    } else {
        None
    };
    with_library(app, move |library| {
        if library.recipes.is_none() {
            if let Some(bytes) = downloaded { remember_recipes(library, &bytes)?; }
        }
        let refreshed = refresh_inventory(library);
        if let Some(expected) = expected_inventory_revision {
            refreshed?;
            if library.inventory.revision().as_deref() != Some(expected.as_str()) {
                return Err("L’inventaire a changé. Réessaie après l’actualisation des syndicats.".into());
            }
        }
        let book = library.recipes.as_ref().ok_or("Catalogue de recettes indisponible.")?;
        let (stock, pending) = match exclude_pending {
            Some(exclude) => (syndicate_recipe_stock(library.inventory.snapshot(), book, exclude), recipes::Counts::new()),
            None => craft_inventory(&library.inventory),
        };
        contextual_recipe_tree(book, &stock, &pending, &item_id, quantity)
    }).await
}

fn syndicate_recipe_stock(
    snapshot: &serde_json::Value,
    book: &recipes::RecipeBook,
    exclude_pending: bool,
) -> recipes::Counts {
    crate::world_view::sacrifice_stock(snapshot, exclude_pending, |id| {
        crate::world_view::syndicate_reusable_blueprint(Some(book), id)
    })
    .into_iter()
    .map(|(id, count)| (id.to_owned(), count))
    .collect()
}
