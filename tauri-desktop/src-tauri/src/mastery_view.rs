use crate::{fetch_json, item_name, refresh_inventory, source_time, Library, BROWSE_EXPORT};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, UNIX_EPOCH},
};
use tauri::Manager;
use wfhelper_rust::{foundry, incarnon, mastery, mastery_roadmap as roadmap, recipes};

#[path = "mastery_codex.rs"]
pub(crate) mod codex;

#[path = "mastery_card_parts.rs"]
mod card_parts;

#[path = "mastery_completion.rs"]
mod completion;

#[path = "mastery_upgrades.rs"]
mod upgrades;
pub(crate) use upgrades::{shard_summary, ShardSummary};

#[path = "mastery_relics.rs"]
mod relic_routes;

#[derive(Serialize)]
pub struct Snapshot {
    source: Option<u64>,
    source_revision: Option<String>,
    warning: Option<String>,
    collection: Vec<Equipment>,
    mastery_history_available: bool,
    account: Option<Account>,
    completion: completion::AccountCompletion,
    completion_error: Option<String>,
    incomplete_sets: Option<Vec<crate::inventory_sets::PrimeSet>>,
    roadmap: Vec<Suggestion>,
    foundry_states_available: bool,
    incarnons: Vec<Incarnon>,
    circuit: Vec<String>,
    catalog_warning: Option<String>,
    objective_materials: Option<ObjectiveMaterials>,
    acquisitions: Option<Vec<Acquisition>>,
    equipment_detail: Option<EquipmentDetail>,
    codex: Option<codex::Codex>,
    codex_detail: Option<codex::Detail<'static>>,
    archon_shards: Option<upgrades::ShardSummary>,
    relic_routes: Option<relic_routes::Report>,
    relic_error: Option<String>,
    platinum_routes: Option<Vec<PlatinumRoute>>,
    roadmap_prices: Option<BTreeMap<String, crate::market_view::RecentQuote>>,
    roadmap_price_warning: Option<String>,
}

#[derive(Serialize)]
struct Equipment {
    name: String,
    id: String,
    image: Option<String>,
    fallback_image: Option<String>,
    category: &'static str,
    owned: Option<bool>,
    current: Option<u8>,
    mastered: bool,
    credited: Option<u8>,
    maximum: Option<u8>,
    xp: Option<u16>,
    remaining_xp: Option<u64>,
    gilding: bool,
    subsumed: Option<bool>,
    prime: Option<bool>,
    vaulted: Option<bool>,
    mastery_required: Option<u16>,
    parts_owned: Option<usize>,
    parts_progress: Option<crate::inventory_sets::MasteryParts>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    components: Vec<card_parts::CardPart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dojo_research: Option<Option<u64>>,
}

#[derive(Serialize)]
struct Account {
    rank: Option<u32>,
    total_xp: Option<u64>,
    observed_xp: Option<u64>,
    xp_into_rank: Option<u64>,
    xp_required: Option<u64>,
    progress: Option<u16>,
    test_ready: Option<bool>,
    banked_rank: Option<u32>,
    easy_rank: Option<u32>,
    ready_rank: Option<u32>,
    objective_rank: Option<u32>,
}

fn observed_account_xp(tracked: &[mastery::MasteryItem<'_>], completion: &completion::AccountCompletion) -> Option<u64> {
    let gear = tracked.iter().filter_map(|item| {
        let status = mastery_equipment_status(item.item_type);
        status.mastery_cap.zip(status.mastery_xp_per_rank)?;
        item.mastery_xp.map(u64::from)
    }).sum::<u64>();
    let xp = gear.saturating_add(completion.observed_xp);
    (xp > 0 && xp <= 9_007_199_254_740_991).then_some(xp)
}

fn account_progress(snapshot: &Value, observed_xp: Option<u64>) -> Option<Account> {
    let explicit = roadmap::account_progress(snapshot);
    if explicit.is_none() && observed_xp.is_none() {
        return None;
    }
    let rank = explicit.as_ref().and_then(|progress| progress.rank);
    let total_xp = explicit.as_ref().and_then(|progress| progress.total_xp);
    let observed_xp = observed_xp.filter(|_| total_xp.is_none());
    let known_ready = rank.zip(observed_xp).and_then(|(rank, xp)| {
        (xp >= roadmap::threshold_xp(rank.checked_add(1)?)).then_some(true)
    });
    Some(Account {
        rank,
        total_xp,
        observed_xp,
        xp_into_rank: explicit.as_ref().and_then(|progress| progress.xp_into_rank),
        xp_required: explicit.as_ref().and_then(|progress| progress.xp_required),
        progress: explicit.as_ref().and_then(|progress| progress.percent_to_next),
        test_ready: explicit.and_then(|progress| progress.rank_test_ready).or(known_ready),
        banked_rank: None,
        easy_rank: None,
        ready_rank: None,
        objective_rank: None,
    })
}

fn covered_mastery_rank(xp: u64) -> u32 {
    let (mut low, mut high) = (0, u32::MAX);
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if roadmap::threshold_xp(mid) <= xp { low = mid; }
        else { high = mid - 1; }
    }
    low
}

fn projected_mastery_rank(rank: Option<u32>, total: Option<u64>, gain: u64) -> Option<u32> {
    let xp = total?.checked_add(gain)?;
    Some(rank?.max(covered_mastery_rank(xp)))
}

fn has_mastery_history(snapshot: &Value) -> bool {
    snapshot["XPInfo"].as_array().is_some_and(|rows| rows.iter().any(|row| {
        row["ItemType"].as_str().is_some_and(|id| id.starts_with("/Lotus/")) && row["XP"].is_u64()
    }))
}

fn untracked_mastery_xp(status: crate::inventory_sets::EquipmentStatus, history_available: bool) -> (Option<u8>, Option<u64>) {
    let remaining = history_available.then(|| {
        status.mastery_cap.zip(status.mastery_xp_per_rank).map(|(cap, per_rank)| u64::from(cap) * per_rank)
    }).flatten();
    (status.mastery_cap, remaining)
}

#[derive(Serialize)]
struct Suggestion {
    id: String,
    name: String,
    xp: Option<u64>,
    action: &'static str,
    ready: bool,
    blueprint_credits: Option<u64>,
    foundry_state: Option<&'static str>,
    #[serde(skip)]
    access: roadmap::Access,
}

fn order_suggestions(suggestions: &mut [Suggestion], remaining: &BTreeMap<&str, Option<u64>>) {
    let remaining_xp = |item: &Suggestion| {
        item.xp.or_else(|| remaining.get(item.id.as_str()).copied().flatten())
    };
    suggestions.sort_by(|a, b| {
        a.access.cmp(&b.access)
            .then_with(|| remaining_xp(b).cmp(&remaining_xp(a)))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[derive(Serialize)]
struct PlatinumRoute {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    xp: Option<u64>,
    image: Option<String>,
    fallback_image: Option<String>,
    parts: Vec<PlatinumPart>,
    resources: Vec<PlatinumPart>,
    direct: bool,
}

#[derive(Serialize)]
struct PlatinumPart {
    id: &'static str,
    name: &'static str,
    missing: u64,
    outside_set: bool,
}

fn platinum_routes(
    inventory: &wfhelper_rust::Inventory,
    targets: &BTreeMap<&str, Option<u64>>,
    recipes: Option<&recipes::RecipeBook>,
    prices: Option<&BTreeMap<String, crate::market_view::RecentQuote>>,
) -> Vec<PlatinumRoute> {
    let eligible: BTreeSet<_> = targets.keys().copied().collect();
    let direct = include_str!("item_catalog/mastery-direct-trades.tsv")
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .filter(|(id, _)| eligible.contains(id))
        .collect::<BTreeMap<_, _>>();
    let (stock, pending) = crate::foundry_view::craft_inventory(inventory);
    let mut extra_sets = Vec::new();
    let mut extra_direct = Vec::new();
    if let Some(prices) = prices.filter(|prices| !prices.is_empty()) {
        for id in masterable_ids().filter(|id| eligible.contains(id) && !direct.contains_key(id)
            && !crate::inventory_sets::has_mastery_set(id)) {
            let Some(parts) = card_parts::market_parts(id, |key| prices.contains_key(key), recipes) else { continue };
            if parts.is_empty() {
                extra_direct.push((id, category(id, None)));
                continue;
            }
            extra_sets.push((id, category(id, None), parts));
        }
    }
    crate::inventory_sets::missing_mastery_set_parts(inventory, &eligible, recipes, &extra_sets)
        .filter_map(|(id, group, mut parts)| {
            let mut resources = Vec::new();
            let set_parts = parts.len();
            for (key, required) in card_parts::prerequisites(id) {
                if parts.iter().any(|(part, _)| *part == key) { continue; }
                let mut missing = required.saturating_sub(stock.get(key).copied().unwrap_or_default());
                if missing == 0 { continue; }
                if key.starts_with("/Lotus/Weapons/") {
                    for blueprint in crate::item_catalog::component_blueprints(key, recipes) {
                        missing = missing.saturating_sub(pending.get(blueprint).copied().unwrap_or_default());
                    }
                    if missing > 0 { parts.push((key, missing)); }
                } else {
                    resources.push(PlatinumPart { id: key, name: item_name(key), missing, outside_set: true });
                }
            }
            if parts.is_empty() { return None; }
            let mut route = platinum_route(id, group, parts, targets[id]);
            for prerequisite in &mut route.parts[set_parts..] {
                prerequisite.outside_set = true;
            }
            route.resources = resources;
            Some(route)
        })
        .chain(direct.into_iter().chain(extra_direct)
            .map(|(id, group)| platinum_route(id, group, Vec::new(), targets[id])))
        .collect()
}

fn platinum_route(
    id: &'static str,
    group: &str,
    parts: Vec<(&'static str, u64)>,
    xp: Option<u64>,
) -> PlatinumRoute {
    let metadata = crate::item_catalog::presentation(id);
    let category = match group {
        "Primary" => "Principales",
        "Secondary" => "Secondaires",
        "Melee" => "Mêlée",
        "Archwing" | "Arch-Gun" | "Arch-Melee" => "Archwing",
        "Sentinels" | "SentinelWeapons" | "Companions" => "Compagnons",
        "Necramechs" => "Nécramechs",
        _ if id.contains("/EntratiMech/") => "Nécramechs",
        _ => category(id, None),
    };
    let xp = xp.or_else(|| match group {
        "Archwing" | "Sentinels" | "Warframes" if category != "Nécramechs" => Some(6000),
        "Primary" | "Secondary" | "Melee" | "Arch-Gun" | "Arch-Melee" | "SentinelWeapons" => Some(3000),
        _ => None,
    });
    PlatinumRoute {
        id,
        name: metadata.name,
        category,
        xp,
        image: metadata.image,
        fallback_image: metadata.fallback_image,
        direct: parts.is_empty(),
        resources: Vec::new(),
        parts: parts.into_iter().map(|(id, missing)| PlatinumPart {
            id, name: item_name(id), missing, outside_set: false,
        }).collect(),
    }
}

#[derive(Clone, Default, Serialize)]
struct AcquisitionSources {
    market: bool,
    market_credits: Option<u64>,
    dojo: bool,
    dojo_credits: Option<u64>,
}

#[derive(Serialize)]
struct Acquisition {
    id: String,
    name: String,
    sources: AcquisitionSources,
}

pub(super) const MASTERABLE_IDS: &str = include_str!("wfcd-masterable-1.1276.6.txt");

pub(crate) fn masterable_ids() -> impl Iterator<Item = &'static str> {
    // Same eligible equipment as Electron 06fa6897 getAllMasterableItems.
    crate::equipment_catalog::ids().filter(|id| !matches!(*id,
        "/Lotus/Powersuits/SiriusOrion/OrionSuit" // SpecialItems
        | "/Lotus/Weapons/Tenno/Archwing/Melee/PrimeCorufell/PrimeCorufellScytheWeapon" // Arch-Melee
        | "/Lotus/Weapons/Tenno/Grimoire/TnDoppelgangerGrimoire" // Canonical Grimoire
    )).chain(crate::inventory_sets::VENARI_MASTERY_IDS)
        .chain(mastery::modular_weapon_ids()).chain([mastery::PLEXUS_ID])
        .chain(mastery::K_DRIVE_DECKS)
}

#[cfg(test)]
#[test]
fn bundled_mastery_matches_the_electron_catalogue_without_unobserved_variants() {
    let catalogue: BTreeSet<_> = masterable_ids().collect();
    assert_eq!(catalogue.len(), 819);
    assert!(catalogue.contains("/Lotus/Weapons/Tenno/Grimoire/TnGrimoire"));
    assert!(!catalogue.contains("/Lotus/Weapons/Tenno/Grimoire/TnDoppelgangerGrimoire"));
    assert!(!catalogue.contains("/Lotus/Powersuits/SiriusOrion/OrionSuit"));
    assert!(!catalogue.contains("/Lotus/Weapons/Tenno/Archwing/Melee/PrimeCorufell/PrimeCorufellScytheWeapon"));
}

fn catalogue_progress(snapshot: &Value) -> (BTreeSet<&'static str>, Vec<mastery::MasteryItem<'_>>) {
    let catalogue: BTreeSet<_> = masterable_ids().collect();
    let mut tracked = mastery::tracked_with_catalog(snapshot, |id| {
        let equipment = mastery_equipment_status(id);
        (equipment.mastery_cap, equipment.mastery_xp_per_rank)
    });
    // Resolve aliases and modular parts first. Only catalogue entries can earn
    // mastery XP or appear in the collection and its roadmap.
    tracked.retain(|item| catalogue.contains(item.item_type));
    (catalogue, tracked)
}

pub(crate) fn mastery_equipment_status(id: &str) -> crate::inventory_sets::EquipmentStatus {
    let mut status = crate::inventory_sets::equipment_status(id);
    if id == mastery::PLEXUS_ID || mastery::K_DRIVE_DECKS.contains(&id) {
        status.prime = Some(false);
        status.mastery_cap = Some(30);
        status.mastery_xp_per_rank = Some(200);
    }
    if mastery::modular_weapon_kind(id).is_some() {
        status.mastery_cap = Some(30);
        status.mastery_xp_per_rank = Some(100);
    }
    status
}

fn mastery_item_name(id: &str) -> &str {
    if id == mastery::PLEXUS_ID { "Plexus" } else { item_name(id) }
}

fn include_mastery_equipment(id: &str, hide_founder: bool) -> bool {
    !hide_founder || !matches!(id,
        "/Lotus/Powersuits/Excalibur/ExcaliburPrime"
        | "/Lotus/Weapons/Tenno/Pistol/LatoPrime"
        | "/Lotus/Weapons/Tenno/Melee/LongSword/SkanaPrime"
    )
}

struct AcquisitionCatalog {
    by_blueprint: BTreeMap<String, String>,
    by_product: BTreeMap<String, AcquisitionSources>,
}

impl AcquisitionCatalog {
    fn offers(
        &self,
        inventory: &wfhelper_rust::Inventory,
        excluded: &BTreeSet<&str>,
        included: impl Fn(&str) -> bool,
    ) -> Vec<Acquisition> {
        let held: BTreeSet<_> = inventory.rows.iter()
            .filter(|(group, _, count)| group == "Recipes" && *count > 0)
            .filter_map(|(_, blueprint, _)| self.by_blueprint.get(blueprint).map(String::as_str))
            .collect();
        self.by_product.iter()
            .filter(|(id, _)| included(id) && !excluded.contains(id.as_str()) && !held.contains(id.as_str()))
            .map(|(id, sources)| Acquisition {
                id: id.clone(), name: item_name(id).into(), sources: sources.clone(),
            })
            .collect()
    }
}

fn acquisition_sources<'a>(
    recipes: &'a Value,
    dojo: &Value,
    eligible: impl Fn(&str) -> bool,
) -> Result<BTreeMap<&'a str, AcquisitionSources>, String> {
    let recipes = recipes
        .as_object()
        .ok_or("Catalogue des schémas invalide.")?;
    let research = dojo["research"]
        .as_object()
        .ok_or("Catalogue des recherches du Dojo invalide.")?;
    let mut result = BTreeMap::<_, AcquisitionSources>::new();
    let cheapest = |current: Option<u64>, candidate: Option<u64>| match (current, candidate) {
        (Some(old), Some(new)) => Some(old.min(new)),
        _ => current.or(candidate),
    };
    for (blueprint, recipe) in recipes {
        let Some(id) = recipe["resultType"].as_str() else {
            continue;
        };
        if !eligible(id) || !recipe["ingredients"].is_array() {
            continue;
        }
        // A blueprint missing its market metadata yields no purchase claim.
        let market = recipe["excludeFromMarket"] == Value::Bool(false)
            || (recipe["excludeFromMarket"].is_null() && recipe["creditsCost"].is_u64());
        let dojo = research.get(blueprint).filter(|entry| entry.is_object());
        if !market && dojo.is_none() {
            continue;
        }
        let sources = result.entry(id).or_default();
        if market {
            sources.market = true;
            sources.market_credits =
                cheapest(sources.market_credits, recipe["creditsCost"].as_u64());
        }
        if let Some(research) = dojo {
            sources.dojo = true;
            sources.dojo_credits =
                cheapest(sources.dojo_credits, research["replicatePrice"].as_u64());
        }
    }
    Ok(result)
}

fn acquisition_catalog() -> Result<&'static AcquisitionCatalog, String> {
    static CATALOG: OnceLock<AcquisitionCatalog> = OnceLock::new();
    static LAST_FAILURE: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    if let Some(catalog) = CATALOG.get() {
        return Ok(catalog);
    }
    let mut last_failure = LAST_FAILURE.lock().map_err(|error| error.to_string())?;
    if let Some(catalog) = CATALOG.get() {
        return Ok(catalog);
    }
    if let Some((_, error)) = last_failure.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(60)) {
        return Err(error.clone());
    }
    let loaded = fetch_acquisition_catalog();
    match loaded {
        Ok(catalog) => {
            *last_failure = None;
            Ok(CATALOG.get_or_init(|| catalog))
        }
        Err(error) => {
            *last_failure = Some((Instant::now(), error.clone()));
            Err(error)
        }
    }
}

fn fetch_acquisition_catalog() -> Result<AcquisitionCatalog, String> {
    let recipes = fetch_json(&format!("{BROWSE_EXPORT}/ExportRecipes.json"))
        .map_err(|_| "Actualisation des recettes indisponible.".to_owned())?;
    let dojo = fetch_json(&format!("{BROWSE_EXPORT}/ExportDojoRecipes.json"))
        .map_err(|_| "Actualisation des recherches du Dojo indisponible.".to_owned())?;
    let masterable: BTreeSet<_> = crate::equipment_catalog::ids().collect();
    let by_product: BTreeMap<_, _> =
        usable_acquisition_sources(&recipes, &dojo, |id| masterable.contains(id))?
            .into_iter()
            .map(|(id, sources)| (id.to_owned(), sources))
            .collect();
    let by_blueprint = recipes
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(blueprint, recipe)| {
            let id = recipe["resultType"].as_str()?;
            by_product
                .contains_key(id)
                .then(|| (blueprint.clone(), id.to_owned()))
        })
        .collect();
    Ok(AcquisitionCatalog {
        by_blueprint,
        by_product,
    })
}

fn usable_acquisition_sources<'a>(
    recipes: &'a Value,
    dojo: &Value,
    eligible: impl Fn(&str) -> bool,
) -> Result<BTreeMap<&'a str, AcquisitionSources>, String> {
    let sources = acquisition_sources(recipes, dojo, eligible)?;
    // WFHelper 2.1.1 acquisition source tests expect over 100 Market and 60 Dojo results.
    // Check both channels before caching, since a truncated export can still be valid JSON.
    let market = sources.values().filter(|row| row.market).count();
    let dojo = sources.values().filter(|row| row.dojo).count();
    if market <= 100 || dojo <= 60 {
        return Err(format!("Catalogue d’acquisition distant incomplet · Marché : {market} · Dojo : {dojo}."));
    }
    Ok(sources)
}

fn bundled_acquisition_catalog() -> &'static AcquisitionCatalog {
    static CATALOG: OnceLock<AcquisitionCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let masterable: BTreeSet<_> = masterable_ids().collect();
        let mut by_product = BTreeMap::<String, AcquisitionSources>::new();
        let mut by_blueprint = BTreeMap::new();
        for (blueprint, product, credits) in market_blueprint_rows() {
            if !masterable.contains(product) {
                continue;
            }
            by_blueprint.insert(blueprint.to_owned(), product.to_owned());
            let sources = by_product.entry(product.to_owned()).or_default();
            sources.market = true;
            if let Some(price) = credits {
                sources.market_credits = Some(sources.market_credits.map_or(price, |old| old.min(price)));
            }
        }
        for row in include_str!("item_catalog/mastery-dojo-research.tsv").lines() {
            let mut fields = row.split('\t');
            let Some((product, credits)) = fields.next().zip(fields.next()) else {
                continue;
            };
            if !masterable.contains(product) {
                continue;
            }
            let sources = by_product.entry(product.to_owned()).or_default();
            sources.dojo = true;
            sources.dojo_credits = credits.parse().ok();
            by_blueprint.extend(fields.map(|blueprint| (blueprint.to_owned(), product.to_owned())));
        }
        by_blueprint.extend(include_str!("item_catalog/mastery-other-blueprints.tsv").lines()
            .filter_map(|row| row.split_once('\t'))
            .filter(|(_, product)| by_product.contains_key(*product))
            .map(|(blueprint, product)| (blueprint.to_owned(), product.to_owned())));
        AcquisitionCatalog { by_blueprint, by_product }
    })
}

fn select_acquisition_catalog(
    live: Result<&'static AcquisitionCatalog, String>,
) -> (&'static AcquisitionCatalog, Option<String>) {
    match live {
        Ok(catalog) => (catalog, None),
        Err(error) => (bundled_acquisition_catalog(), Some(format!("Sources d’acquisition embarquées · {error}"))),
    }
}

#[derive(Serialize)]
struct ObjectiveMaterials {
    credits: Option<ObjectiveCredits>,
    requirements: Vec<Material>,
    unavailable: Vec<String>,
    queued: Vec<String>,
    error: Option<String>,
    goals: Vec<GoalReadiness>,
}

#[derive(Serialize)]
struct ObjectiveCredits {
    needed: Option<String>,
    owned: Option<String>,
    missing: Option<String>,
    unknown_builds: String,
}

fn objective_credits(plan: &recipes::CraftPlan, balance: Option<u64>) -> ObjectiveCredits {
    let known_minimum = plan.unknown_credit_builds == 0 || plan.credits > 0;
    ObjectiveCredits {
        needed: known_minimum.then(|| plan.credits.to_string()),
        owned: balance.map(|quantity| quantity.to_string()),
        missing: balance.and_then(|quantity| {
            let deficit = plan.credits.saturating_sub(quantity);
            (plan.unknown_credit_builds == 0 || deficit > 0).then(|| deficit.to_string())
        }),
        unknown_builds: plan.unknown_credit_builds.to_string(),
    }
}

#[derive(Serialize)]
struct GoalReadiness {
    id: String,
    state: &'static str,
    completeness: Option<f64>,
    parts: Vec<Material>,
    requirements: Vec<Material>,
    credits: Option<ObjectiveCredits>,
}

impl GoalReadiness {
    fn state(id: &str, state: &'static str) -> Self {
        Self { id: id.into(), state, completeness: None, parts: Vec::new(), requirements: Vec::new(), credits: None }
    }

    fn recipe(&mut self, blueprint: &str, recipe: &recipes::Recipe, available: &mut recipes::Counts) {
        let mut needs = recipe.ingredients.clone();
        needs.entry(blueprint.to_owned()).and_modify(|count| *count = count.saturating_add(1)).or_insert(1);
        let ready = needs.iter().all(|(item, needed)| available.get(item).copied().unwrap_or_default() >= *needed);
        let satisfied = needs.iter()
            .filter(|(item, needed)| available.get(*item).copied().unwrap_or_default() >= **needed).count();
        self.state = if ready { "ready" } else { "materials" };
        self.completeness = Some(satisfied as f64 / needs.len() as f64);
        self.parts = needs.into_iter().map(|(item, needed)| {
            let stock = available.entry(item.clone()).or_default();
            let owned = *stock;
            if ready {
                let preserved = u64::from(recipe.reusable && item == blueprint);
                *stock = stock.saturating_sub(needed - preserved);
            }
            Material { name: item_name(&item).into(), id: item, needed: needed.to_string(),
                owned: owned.to_string(), missing: needed.saturating_sub(owned).to_string() }
        }).collect();
    }
}

#[derive(Serialize)]
struct Material {
    id: String,
    name: String,
    needed: String,
    owned: String,
    missing: String,
}

fn objective_requirements(plan: recipes::CraftPlan) -> Vec<Material> {
    plan.blueprints.into_iter().chain(plan.ingredients).map(|(id, requirement)| Material {
        name: item_name(&id).into(),
        id,
        needed: requirement.needed.to_string(),
        owned: requirement.owned.to_string(),
        missing: requirement.missing().to_string(),
    }).collect()
}

#[derive(Serialize)]
struct EquipmentDetail {
    id: String,
    owned: Option<String>,
    recipes_loaded: bool,
    recipes: Vec<EquipmentRecipe>,
    sources: Option<AcquisitionSources>,
}

#[derive(Serialize)]
struct EquipmentRecipe {
    blueprint: String,
    blueprint_name: String,
    reusable: bool,
    pending: Option<String>,
    credits: Option<String>,
    materials: Vec<EquipmentMaterial>,
}

#[derive(Serialize)]
struct EquipmentMaterial {
    id: String,
    name: String,
    image: Option<String>,
    fallback_image: Option<String>,
    needed: String,
    available: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct WorldItemDetail {
    description: Option<&'static str>,
    image: Option<String>,
    fallback_image: Option<String>,
    category: Option<&'static str>,
    prime: Option<bool>,
    vaulted: Option<bool>,
    mastered: bool,
    owned: Option<bool>,
    recipes: Option<Vec<EquipmentRecipe>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<RecipeParent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    relic_stock: Option<BTreeMap<String, [u64; 4]>>,
}

#[derive(Serialize)]
struct RecipeParent {
    id: String,
    name: String,
}

// A component blueprint belongs to the final equipment, but ordinary crafting
// resources (including Forma) must not link to an arbitrary consumer.
fn recipe_parent(id: &str, book: Option<&recipes::RecipeBook>) -> Option<RecipeParent> {
    let result = book.and_then(|recipes| recipes.get(id)).map(|recipe| recipe.product.as_str())
        .or_else(|| bundled_acquisition_catalog().by_blueprint.get(id).map(String::as_str));
    let part = result.unwrap_or(id);
    let component = ["/Types/Recipes/", "/WeaponParts/", "/WeaponPart/",
        "/WarframeParts/", "/WarframePart/", "/LandingCraftRecipes/"]
        .iter().any(|segment| part.contains(segment));
    let parent = if component {
        let mut consumers = book?.values()
            .filter(|recipe| recipe.ingredients.contains_key(part))
            .map(|recipe| recipe.product.as_str());
        let first = consumers.next()?;
        if consumers.any(|other| other != first) { return None }
        first
    } else {
        result?
    };
    if parent == id || !crate::item_catalog::contains(parent) { return None }
    Some(RecipeParent { id: parent.into(), name: crate::item_catalog::name(parent).into() })
}

#[test]
fn component_parent_resolves_recipe_chains_but_not_ambiguous_or_shared_materials() {
    let blueprint = "/Lotus/Types/Recipes/Components/FormaBlueprint";
    let forma = "/Lotus/Types/Items/MiscItems/Forma";
    let chassis = "/Lotus/Types/Recipes/WarframeRecipes/RhinoChassisComponent";
    let chassis_bp = "/Lotus/Types/Recipes/WarframeRecipes/RhinoChassisBlueprint";
    let rhino = "/Lotus/Powersuits/Rhino/Rhino";
    let mut book = recipes::parse_recipe_export(&json!({
        (blueprint): {"resultType": forma, "ingredients": []},
        (chassis_bp): {"resultType": chassis, "ingredients": []},
        "/Lotus/Types/Recipes/WarframeRecipes/RhinoBlueprint": {
            "resultType": rhino, "ingredients": [{"ItemType": chassis}, {"ItemType": forma}]
        }
    })).unwrap();
    assert_eq!(recipe_parent(blueprint, Some(&book)).unwrap().id, forma);
    assert!(recipe_parent(forma, Some(&book)).is_none());
    assert_eq!(recipe_parent(chassis, Some(&book)).unwrap().id, rhino);
    assert_eq!(recipe_parent(chassis_bp, Some(&book)).unwrap().id, rhino);
    book.get_mut(blueprint).unwrap().ingredients.insert(chassis.into(), 1);
    assert!(recipe_parent(chassis, Some(&book)).is_none());
}

fn component_relic_stock(
    requested: bool,
    trusted: bool,
    recipes: Option<&[EquipmentRecipe]>,
    rows: &[(String, String, u64)],
) -> Option<BTreeMap<String, [u64; 4]>> {
    (requested && trusted && recipes.is_some_and(|recipes| !recipes.is_empty()))
        .then(|| crate::world_view::relic_source_stock(rows))
}

#[cfg(test)]
#[test]
fn component_sources_never_prioritize_stale_stock_or_send_it_to_unrelated_views() {
    let rows = vec![("LevelKeys".into(), "/Lotus/Types/Game/Projections/T1VoidProjectionAPlatinum".into(), 2)];
    let recipes = [EquipmentRecipe {
        blueprint: "test".into(), blueprint_name: "test".into(), reusable: false,
        pending: None, credits: None, materials: vec![],
    }];
    let stock = component_relic_stock(true, true, Some(&recipes), &rows).unwrap();
    assert_eq!(stock["lith s1 relic"], [0, 0, 0, 2]);
    assert!(component_relic_stock(true, false, Some(&recipes), &rows).is_none());
    assert!(component_relic_stock(false, true, Some(&recipes), &rows).is_none());
    assert!(component_relic_stock(true, true, Some(&[]), &rows).is_none());
}

#[tauri::command]
pub(crate) async fn world_item_detail(
    app: tauri::AppHandle,
    id: String,
    include_relic_stock: Option<bool>,
) -> Result<Option<WorldItemDetail>, String> {
    if !id.starts_with("/Lotus/") || id.len() > 500 || id.chars().any(char::is_control) {
        return Err("Identifiant d’objet Warframe invalide.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let masterable = masterable_ids().any(|known| known == id);
        if !masterable && !crate::item_catalog::contains(&id) { return Ok(None) }
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let recipes_available = crate::foundry_view::load_mastery_recipes(&mut library).is_ok();
        let fresh = refresh_inventory(&mut library).is_ok();
        let inventory = &library.inventory;
        let trusted = fresh && source_time(inventory).is_some();
        let tracked = mastery::tracked_with_catalog(inventory.snapshot(), |id| {
            let status = mastery_equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        let equipment = tracked.iter().find(|row| row.item_type == id);
        let observed_category = inventory.rows.iter().find(|(_, candidate, _)| candidate == &id)
            .map(|(group, _, _)| group.as_str());
        let status = mastery_equipment_status(&id);
        let presentation = crate::item_catalog::presentation(&id);
        let stock = trusted.then(|| crate::foundry_view::craft_inventory(inventory));
        let book = library.recipes.as_ref().filter(|_| recipes_available);
        let recipes = book.map(|book| equipment_recipes(&id, book, stock.as_ref()));
        let relic_stock = component_relic_stock(
            include_relic_stock.unwrap_or(false), trusted, recipes.as_deref(), &inventory.rows,
        );
        Ok(Some(WorldItemDetail {
            parent: recipe_parent(&id, book),
            relic_stock,
            description: crate::item_catalog::description(&id),
            image: presentation.image,
            fallback_image: presentation.fallback_image,
            category: (masterable || equipment.is_some()).then(|| category(&id, observed_category)),
            prime: status.prime,
            vaulted: status.vaulted,
            mastered: trusted && equipment.is_some_and(|row| {
                matches!((row.mastery_rank, row.max_rank), (Some(rank), Some(max)) if rank >= max)
            }),
            owned: trusted.then(|| equipment.is_some_and(|row| row.owned))
                .filter(|_| masterable || equipment.is_some()),
            recipes,
        }))
    }).await.map_err(|error| error.to_string())?
}

fn equipment_recipes(
    id: &str,
    book: &recipes::RecipeBook,
    inventory: Option<&(recipes::Counts, recipes::Counts)>,
) -> Vec<EquipmentRecipe> {
    book.iter()
        .filter(|(_, recipe)| recipe.product == id)
        .map(|(blueprint, recipe)| {
            let plan = inventory.and_then(|(stock, pending)| {
                recipes::plan_crafts(
                    book,
                    stock,
                    pending,
                    &recipes::Counts::from([(blueprint.clone(), 1)]),
                )
                .ok()
            });
            let material =
                |id: &str, needed: u64, count: Option<&recipes::Requirement>| {
                    let metadata = crate::item_catalog::presentation(id);
                    EquipmentMaterial {
                        id: id.into(),
                        name: metadata.name.into(),
                        image: metadata.image,
                        fallback_image: metadata.fallback_image,
                        needed: needed.to_string(),
                        available: count.map(|count| count.owned.to_string()),
                    }
                };
            let mut materials = vec![material(
                blueprint,
                1,
                plan.as_ref()
                    .and_then(|plan| plan.blueprints.get(blueprint)),
            )];
            materials.extend(recipe.ingredients.iter().map(|(id, count)| {
                material(
                    id,
                    *count,
                    plan.as_ref().and_then(|plan| plan.ingredients.get(id)),
                )
            }));
            EquipmentRecipe {
                blueprint: blueprint.clone(),
                blueprint_name: crate::item_catalog::name(blueprint).into(),
                reusable: recipe.reusable,
                pending: inventory.map(|(_, pending)| {
                    pending
                        .get(blueprint)
                        .copied()
                        .unwrap_or_default()
                        .to_string()
                }),
                credits: recipe.credits_known.then(|| recipe.credits.to_string()),
                materials,
            }
        })
        .collect()
}

#[derive(Serialize)]
struct Incarnon {
    id: Option<String>,
    name: String,
    image: Option<String>,
    fallback_image: Option<String>,
    kind: &'static str,
    slot: Option<&'static str>,
    owned: Option<bool>,
    blueprint: bool,
    adapters: String,
    unlocked: bool,
    evolution: Option<u8>,
    weeks: Option<usize>,
    installed_variants: Vec<IncarnonVariant>,
}

#[derive(Serialize)]
struct IncarnonVariant {
    id: String,
    name: String,
}

fn category(id: &str, observed: Option<&str>) -> &'static str {
    if id == mastery::PLEXUS_ID || crate::inventory_sets::VENARI_MASTERY_IDS.contains(&id) {
        return "Compagnons";
    }
    if id == mastery::VINQUIBUS_ID {
        return "Principales";
    }
    if mastery::K_DRIVE_DECKS.contains(&id) {
        return "Autres";
    }
    match mastery::modular_weapon_kind(id) {
        Some(mastery::ModularWeaponPart::AmpPrism) => return "Amplificateurs",
        Some(mastery::ModularWeaponPart::KitgunChamber) => return "Secondaires",
        None => {}
    }
    if let Some(category) = crate::item_catalog::mastery_category(id) {
        return category;
    }
    if let Some(kind) = crate::equipment_catalog::active().and_then(|graph| graph.categories.get(id)) {
        match kind.as_str() {
            "Warframe" => return "Warframes",
            "Primary" => return "Principales",
            "Secondary" => return "Secondaires",
            "Melee" => return "Mêlée",
            "Archwing" => return "Archwing",
            "Companion" => return "Compagnons",
            _ => {}
        }
    }
    match observed {
        Some("Suits") => "Warframes",
        Some("LongGuns") => "Principales",
        Some("Pistols") => "Secondaires",
        Some("Melee") => "Mêlée",
        Some("Sentinels" | "SentinelWeapons" | "KubrowPets" | "MoaPets") => "Compagnons",
        Some("SpaceSuits" | "SpaceGuns" | "SpaceMelee") => "Archwing",
        Some("MechSuits") => "Nécramechs",
        Some("OperatorAmps") => "Amplificateurs",
        _ if id.contains("/Archwing/") => "Archwing",
        _ if id.contains("/Powersuits/") => "Warframes",
        _ if id.contains("/LongGuns/") => "Principales",
        _ if id.contains("/Pistols/") => "Secondaires",
        _ if id.contains("/Melee/") => "Mêlée",
        _ if id.contains("/OperatorAmplifiers/") => "Amplificateurs",
        _ if id.contains("/Sentinels/") || id.contains("/Pets/") => "Compagnons",
        _ => "Autres",
    }
}

fn action_label(access: roadmap::Access) -> &'static str {
    match access {
        roadmap::Access::Owned => "Faire progresser",
        roadmap::Access::Gild => "Dorer",
        roadmap::Access::Claimable => "Récupérer en fonderie",
        roadmap::Access::Building => "Fabrication en cours",
        roadmap::Access::Buildable => "Fabriquer",
        roadmap::Access::FoundryParts => "Attendre les composants",
        roadmap::Access::CraftParts => "Fabriquer les composants",
        roadmap::Access::MarketBlueprint => "Acheter le schéma au Marché du jeu",
    }
}

static INCARNON_CATALOG: OnceLock<Value> = OnceLock::new();

fn prepare_relic_routes(explicit: bool, fetch: impl FnOnce() -> Result<(), String>) -> Option<String> {
    if explicit { fetch().err() } else { None }
}

fn catalog() -> Result<&'static Value, String> {
    if let Some(value) = INCARNON_CATALOG.get() {
        return Ok(value);
    }
    let names: HashMap<String, String> =
        serde_json::from_str(include_str!("../../../src/data/itemNames/en.json"))
            .map_err(|error| error.to_string())?;
    let mut entries = offline_incarnon_entries();
    for (export, accept) in [
        ("ExportWeapons", false),
        ("ExportResources", true),
        ("ExportRecipes", false),
    ] {
        let body = fetch_json(&format!("{BROWSE_EXPORT}/{export}.json"))?;
        for (id, row) in body.as_object().ok_or("Catalogue public non reconnu")? {
            if accept && !id.contains("/IncarnonAdapters/") {
                continue;
            }
            let bundled = entries.get(id);
            let name = row["name"].as_str().filter(|name| !name.is_empty()).and_then(|raw| {
                names.get(raw).map(String::as_str).or_else(|| (!raw.starts_with('/')).then_some(raw))
            }).or_else(|| bundled.and_then(|entry| entry["name"].as_str())).unwrap_or(id);
            let category = row["productCategory"].as_str()
                .or_else(|| bundled.and_then(|entry| entry["productCategory"].as_str()));
            let product = row["resultType"].as_str()
                .or_else(|| bundled.and_then(|entry| entry["buildsProduct"].as_str()));
            let native = bundled.is_some_and(|entry| entry["incarnon"] == true)
                || row["tags"].as_array().is_some_and(|tags| tags.iter().any(|tag| tag == "Incarnon"));
            entries.insert(id.clone(), json!({
                "name": name,
                "productCategory": category,
                "buildsProduct": product,
                "incarnon": native
            }));
        }
    }
    Ok(INCARNON_CATALOG.get_or_init(|| Value::Object(entries)))
}

fn offline_incarnon_entries() -> serde_json::Map<String, Value> {
    include_str!("item_catalog/mastery-incarnons.tsv").lines().filter_map(|line| {
        let mut fields = line.split('\t');
        let (id, name, category, product, native) = (
            fields.next()?, fields.next()?, fields.next()?, fields.next()?, fields.next()?,
        );
        Some((id.into(), json!({
            "name": name, "productCategory": category,
            "buildsProduct": (!product.is_empty()).then_some(product), "incarnon": native == "1",
        })))
    }).collect()
}

pub(super) static OFFLINE_INCARNON_CATALOG: std::sync::LazyLock<Value> =
    std::sync::LazyLock::new(|| Value::Object(offline_incarnon_entries()));

fn foundry_suggestions(
    inventory: &wfhelper_rust::Inventory,
    book: &recipes::RecipeBook,
    tracked: &[mastery::MasteryItem<'_>],
    masterable: &BTreeSet<&str>,
) -> Vec<Suggestion> {
    let excluded: BTreeSet<_> = tracked.iter().filter(|item| item.owned || matches!((item.mastery_rank, item.max_rank), (Some(rank), Some(max)) if rank >= max)).map(|item| item.item_type).collect();
    let mut stock = recipes::Counts::new();
    for (_, id, count) in &inventory.rows {
        let value = stock.entry(id.clone()).or_default();
        *value = (*value).max(*count);
    }
    let mut pending = recipes::Counts::new();
    let mut pending_products = recipes::Counts::new();
    let mut access = BTreeMap::<&str, roadmap::Access>::new();
    let mut market_blueprints = BTreeMap::<&str, Option<u64>>::new();
    let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
    for order in foundry::pending_orders(inventory.snapshot()) {
        *pending.entry(order.blueprint.clone()).or_default() += 1;
        if let Some(recipe) = book.get(&order.blueprint) {
            let products = pending_products.entry(recipe.product.clone()).or_default();
            *products = products.saturating_add(recipe.output);
            let candidate = match order.status(now) {
                foundry::DeadlineStatus::Ready => roadmap::Access::Claimable,
                foundry::DeadlineStatus::Building => roadmap::Access::Building,
                foundry::DeadlineStatus::Unknown => continue,
            };
            access
                .entry(&recipe.product)
                .and_modify(|old| *old = (*old).min(candidate))
                .or_insert(candidate);
        }
    }
    for (blueprint, recipe) in book {
        if access.contains_key(recipe.product.as_str())
            || excluded.contains(recipe.product.as_str())
            || !masterable.contains(recipe.product.as_str())
        {
            continue;
        }
        let held = stock.get(blueprint).copied().unwrap_or_default();
        let reserved = pending.get(blueprint).copied().unwrap_or_default();
        if held == 0 || (!recipe.reusable && held <= reserved) {
            continue;
        }
        let mut waiting = false;
        let covered = recipe.ingredients.iter().all(|(id, needed)| {
            let missing = needed.saturating_sub(stock.get(id).copied().unwrap_or_default());
            waiting |= missing > 0;
            pending_products.get(id).copied().unwrap_or_default() >= missing
        });
        if covered && waiting {
            access.insert(&recipe.product, roadmap::Access::FoundryParts);
            continue;
        }
        let goals = recipes::Counts::from([(blueprint.clone(), 1)]);
        if let Ok(plan) = recipes::plan_craft_chain(book, &stock, &pending, &goals) {
            if plan.requirements.has_required_items() {
                access.insert(
                    &recipe.product,
                    if plan.subcrafts.is_empty() {
                        roadmap::Access::Buildable
                    } else {
                        roadmap::Access::CraftParts
                    },
                );
            }
        }
    }
    for (blueprint, product, credits) in market_blueprint_rows() {
        if !masterable.contains(product) || excluded.contains(product) || access.contains_key(product)
            || pending_products.contains_key(product) || stock.get(blueprint).copied().unwrap_or_default() > 0
        {
            continue;
        }
        let Some(recipe) = book.get(blueprint).filter(|recipe| recipe.product == product) else {
            continue;
        };
        if recipe.ingredients.iter().all(|(id, needed)| stock.get(id).copied().unwrap_or_default() >= *needed) {
            market_blueprints.entry(product).and_modify(|previous| {
                if credits.is_some() && (previous.is_none() || credits < *previous) {
                    *previous = credits;
                }
            }).or_insert(credits);
        }
    }
    access.extend(market_blueprints.keys().map(|&id| (id, roadmap::Access::MarketBlueprint)));
    access
        .into_iter()
        .filter(|(id, _)| masterable.contains(id) && !excluded.contains(id))
        .map(|(id, access)| Suggestion {
            id: id.into(),
            name: item_name(id).into(),
            xp: None,
            action: action_label(access),
            access,
            ready: access == roadmap::Access::Claimable,
            blueprint_credits: market_blueprints.get(id).copied().flatten(),
            foundry_state: match access {
                roadmap::Access::Claimable => Some("claimable"),
                roadmap::Access::Building => Some("building"),
                roadmap::Access::Buildable => Some("buildable"),
                roadmap::Access::FoundryParts => Some("waiting"),
                roadmap::Access::CraftParts => Some("craft-parts"),
                _ => None,
            },
        })
        .collect()
}

fn market_blueprint_rows() -> impl Iterator<Item = (&'static str, &'static str, Option<u64>)> {
    include_str!("item_catalog/mastery-market-blueprints.tsv").lines().filter_map(|row| {
        let (blueprint, product_and_price) = row.split_once('\t')?;
        let (product, credits) = product_and_price.split_once('\t')?;
        Some((blueprint, product, credits.parse().ok()))
    })
}

fn objective_materials(
    ids: &[String],
    equipment: &[Equipment],
    inventory: &wfhelper_rust::Inventory,
    book: &recipes::RecipeBook,
    include_goal_requirements: bool,
) -> ObjectiveMaterials {
    let rows: BTreeMap<_, _> = equipment.iter().map(|row| (row.id.as_str(), row)).collect();
    let mut stock = recipes::Counts::new();
    for (group, id, count) in &inventory.rows {
        if matches!(
            group.as_str(),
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
            let held = stock.entry(id.clone()).or_default();
            *held = (*held).max(*count);
        }
    }
    let mut foundry_products = BTreeSet::new();
    let mut pending = recipes::Counts::new();
    for order in foundry::pending_orders(inventory.snapshot()) {
        if let Some(recipe) = book.get(&order.blueprint) {
            foundry_products.insert(recipe.product.as_str());
        }
        *pending.entry(order.blueprint).or_default() += 1;
    }
    let available = |id: &str| {
        let count = stock.get(id).copied().unwrap_or_default();
        if book.get(id).is_some_and(|recipe| recipe.reusable) {
            count
        } else {
            count.saturating_sub(pending.get(id).copied().unwrap_or_default())
        }
    };
    let mut by_product = BTreeMap::<&str, &str>::new();
    for (blueprint, recipe) in book {
        let current = by_product
            .entry(recipe.product.as_str())
            .or_insert(blueprint);
        if available(blueprint.as_str()) > available(*current) {
            *current = blueprint;
        }
    }
    let mut result = ObjectiveMaterials {
        credits: None,
        requirements: Vec::new(),
        unavailable: Vec::new(),
        queued: Vec::new(),
        error: None,
        goals: Vec::new(),
    };
    let mut goals = recipes::Counts::new();
    let mut ordered_goals = Vec::new();
    let mut budget = stock.clone();
    for blueprint in pending.keys() {
        budget.insert(blueprint.clone(), available(blueprint));
    }
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(id) {
            continue;
        }
        let mut readiness = GoalReadiness::state(id, "unavailable");
        if let Some(item) = rows.get(id.as_str()).filter(|row| row.owned == Some(true) || row.mastered) {
            readiness.state = if item.mastered { "mastered" } else { "owned" };
        } else if foundry_products.contains(id.as_str()) {
            result.queued.push(item_name(id).into());
            readiness.state = "queued";
        } else if let Some(blueprint) = by_product.get(id.as_str()) {
            goals.insert((*blueprint).into(), 1);
            ordered_goals.push((result.goals.len(), *blueprint));
            readiness.recipe(blueprint, &book[*blueprint], &mut budget);
        } else {
            result.unavailable.push(item_name(id).into());
        }
        result.goals.push(readiness);
    }
    if goals.is_empty() {
        return result;
    }
    let blueprints: Vec<_> = ordered_goals.iter().map(|(_, blueprint)| *blueprint).collect();
    let plans = if include_goal_requirements {
        recipes::plan_craft_chain_by_goal(book, &stock, &pending, &blueprints)
    } else {
        recipes::plan_craft_chain(book, &stock, &pending, &goals).map(|plan| (plan, Vec::new()))
    };
    let (plan, per_goal) = match plans {
        Ok((plan, details)) => (plan.requirements, details),
        Err(error) => {
            result.error = Some(error);
            return result;
        }
    };
    result.credits = Some(objective_credits(&plan, inventory.snapshot()["RegularCredits"].as_u64()));
    result.requirements = objective_requirements(plan);
    // Like Electron's buildMasteryPlan, totals show available stock while
    // each pin only reports the units assigned to it.
    for row in &mut result.requirements {
        row.owned = available(&row.id).to_string();
    }
    for ((index, _), plan) in ordered_goals.into_iter().zip(per_goal) {
        let goal = &mut result.goals[index];
        if goal.state == "ready" && (plan.needs_subcrafts || !plan.requirements.has_required_items()) {
            goal.state = "materials";
        }
        goal.credits = Some(objective_credits(&plan.requirements, None));
        goal.requirements = objective_requirements(plan.requirements);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    // Electron 06fa6897 computeMasteryProgress, bundled PEP 0.6.8 and WFCD 1.1276.6.
    #[test]
    fn mastery_catalogue_excludes_unlisted_observations_but_credits_aliases() {
        let snapshot = json!({
            "Suits": [
                {"ItemType":"/Lotus/Powersuits/SiriusOrion/OrionSuit","XP":900000},
                {"ItemType":"/Lotus/Powersuits/Excalibur/ExcaliburPrime","XP":900000}
            ],
            "SpaceMelee": [
                {"ItemType":"/Lotus/Weapons/Tenno/Archwing/Melee/PrimeCorufell/PrimeCorufellScytheWeapon","XP":450000}
            ],
            "MechSuits": [
                {"ItemType":"/Lotus/Powersuits/EntratiMech/ThanoTech","XP":1600000,"Polarized":5}
            ],
            "OperatorAmps": [
                {"ItemType":"/Lotus/Weapons/Operator/Pistols/DrifterPistol/DrifterPistolPlayerWeapon","XP":450000}
            ],
            "XPInfo": [
                {"ItemType":"/Lotus/Powersuits/EntratiMech/NechroTech","XP":1600000},
                {"ItemType":"/Lotus/Weapons/Tenno/Grimoire/TnDoppelgangerGrimoire","XP":450000},
                {"ItemType":"/Lotus/QA/NoSuchItem","XP":1000}
            ]
        });
        let (catalogue, tracked) = catalogue_progress(&snapshot);
        let credits: BTreeMap<_, _> = tracked.iter()
            .map(|row| (row.item_type, row.mastery_xp)).collect();
        assert_eq!(credits, BTreeMap::from([
            ("/Lotus/Powersuits/EntratiMech/ThanoTech", Some(8000)),
            ("/Lotus/Powersuits/EntratiMech/NechroTech", Some(8000)),
            ("/Lotus/Powersuits/Excalibur/ExcaliburPrime", Some(6000)),
            ("/Lotus/Weapons/Tenno/Grimoire/TnGrimoire", Some(3000)),
            ("/Lotus/Weapons/Operator/Pistols/DrifterPistol/DrifterPistolPlayerWeapon", Some(3000)),
        ]));
        assert!(tracked.iter().all(|row| catalogue.contains(row.item_type)));
        assert_eq!(observed_account_xp(&tracked, &completion::project(&snapshot, None)), Some(28000));
    }

    #[test]
    fn mastery_catalogue_uses_exported_categories_even_without_owned_equipment() {
        let catalogue: BTreeSet<_> = masterable_ids().collect();
        let mut totals = BTreeMap::new();
        for id in catalogue {
            *totals.entry(category(id, None)).or_insert(0) += 1;
        }
        assert_eq!(totals, BTreeMap::from([
            ("Warframes", 119), ("Principales", 196), ("Secondaires", 154),
            ("Mêlée", 235), ("Compagnons", 66), ("Archwing", 33),
            ("Amplificateurs", 9), ("Nécramechs", 2), ("Autres", 5),
        ]));
        assert_eq!(category("/Lotus/Powersuits/EntratiMech/ThanoTech", Some("MechSuits")), "Nécramechs");
        assert_eq!(category("/Lotus/Powersuits/EntratiMech/NechroTech", None), "Nécramechs");
        let sirocco = "/Lotus/Weapons/Operator/Pistols/DrifterPistol/DrifterPistolPlayerWeapon";
        assert_eq!(category(sirocco, Some("OperatorAmps")), "Amplificateurs");
    }

    #[test]
    fn roadmap_does_not_fetch_relic_tables_on_a_cold_cache() {
        let no_network = || panic!("a cache lookup must not fetch relic tables");
        assert!(prepare_relic_routes(false, no_network).is_none());
        let explicit = prepare_relic_routes(true, || Err("fixture unavailable".into()));
        assert_eq!(explicit.as_deref(), Some("fixture unavailable"));
    }

    #[test]
    fn dojo_research_badges_follow_exact_recipe_products() {
        let wraith = "/Lotus/Weapons/ClanTech/Chemical/FlameThrowerWraith";
        let regular = "/Lotus/Weapons/ClanTech/Chemical/FlameThrower";
        let unrelated = "/Lotus/Weapons/Tenno/Rifle/BratonPrime";
        assert_eq!(crate::inventory_sets::dojo_research(wraith), Some(Some(20000)));
        assert_eq!(crate::inventory_sets::dojo_research(regular), Some(Some(15000)));
        assert_eq!(crate::inventory_sets::dojo_research(unrelated), None);
        assert_eq!(crate::inventory_sets::dojo_research("/Lotus/Unknown/FlameThrowerWraith"), None);
    }

    #[test]
    fn catalogue_xp_for_missing_equipment_keeps_exact_caps_and_requires_history() {
        let rhino = "/Lotus/Powersuits/Rhino/Rhino";
        let bramma = "/Lotus/Weapons/Grineer/Bows/GrnBow/GrnBowWeapon";
        let voidrig = "/Lotus/Powersuits/EntratiMech/NechroTech";
        let onos = "/Lotus/Weapons/Thanotech/EntratiWristGun/EntratiWristGunWeapon";
        let known_snapshot = json!({"XPInfo":[{"ItemType":"/Lotus/Observed","XP":1000}]});
        let incomplete = json!({"XPInfo":[]});
        let xp = |id, source| untracked_mastery_xp(crate::inventory_sets::equipment_status(id), has_mastery_history(source));
        assert_eq!(xp(rhino, &known_snapshot), (Some(30), Some(6000)));
        assert_eq!(xp(bramma, &known_snapshot), (Some(40), Some(4000)));
        assert_eq!(xp(voidrig, &known_snapshot), (Some(40), Some(8000)));
        assert_eq!(xp(onos, &known_snapshot), (Some(30), Some(3000)));
        assert_eq!(xp(rhino, &incomplete), (Some(30), None));
    }

    #[test]
    fn founder_preference_uses_exact_ids_without_hiding_homonyms() {
        let founder = "/Lotus/Weapons/Tenno/Pistol/LatoPrime";
        assert!(include_mastery_equipment(founder, false));
        assert!(!include_mastery_equipment(founder, true));
        assert!(!include_mastery_equipment("/Lotus/Powersuits/Excalibur/ExcaliburPrime", true));
        assert!(!include_mastery_equipment("/Lotus/Weapons/Tenno/Melee/LongSword/SkanaPrime", true));
        assert!(include_mastery_equipment("/Lotus/Weapons/Tenno/Pistol/Lato", true));
        assert!(include_mastery_equipment("/Lotus/Unknown/LatoPrime", true));
    }

    #[test]
    fn mastery_equipment_status_never_substitutes_a_base_item_or_an_unknown_modular_id() {
        use crate::inventory_sets::{EquipmentStatus, equipment_status};
        let rhino = "/Lotus/Powersuits/Rhino/Rhino";
        let prime = "/Lotus/Powersuits/Rhino/RhinoPrime";
        let braton = "/Lotus/Weapons/Tenno/Rifle/BratonPrime";
        let hek = "/Lotus/Weapons/Syndicates/SteelMeridian/LongGuns/SMHek";
        assert_eq!(equipment_status(rhino).prime, Some(false));
        assert_eq!(equipment_status(prime).vaulted, Some(true));
        assert_eq!(equipment_status(braton).vaulted, Some(false));
        assert_eq!(equipment_status(braton).mastery_required, Some(8));
        assert_eq!(equipment_status(hek).mastery_required, Some(12));
        assert_eq!(equipment_status("/Lotus/Unknown/RhinoPrime"), EquipmentStatus::default());
    }

    #[test]
    fn recommended_roadmap_orders_fabrication_by_xp_within_each_access_state() {
        let suggestion = |id: &str, name: &str, access, xp| Suggestion {
            id: id.into(),
            name: name.into(),
            xp,
            action: action_label(access),
            ready: access == roadmap::Access::Claimable,
            blueprint_credits: None,
            foundry_state: None,
            access,
        };
        let mut suggestions = [
            suggestion("/built-weapon", "Arme", roadmap::Access::Buildable, None),
            suggestion("/sold-frame", "Warframe du Marché", roadmap::Access::MarketBlueprint, Some(6000)),
            suggestion("/unknown", "Ancien équipement", roadmap::Access::Buildable, None),
            suggestion("/owned", "Équipement possédé", roadmap::Access::Owned, Some(100)),
            suggestion("/built-frame", "Warframe en Fonderie", roadmap::Access::Buildable, None),
        ];
        let remaining = BTreeMap::from([
            ("/built-frame", Some(6000)),
            ("/built-weapon", Some(3000)),
        ]);
        order_suggestions(&mut suggestions, &remaining);
        assert_eq!(
            suggestions.each_ref().map(|item| item.id.as_str()),
            ["/owned", "/built-frame", "/built-weapon", "/unknown", "/sold-frame"]
        );
    }

    #[test]
    fn roadmap_recommends_only_confirmed_market_blueprints_whose_ingredients_are_held() {
        let rhino = "/Lotus/Powersuits/Rhino/Rhino";
        let boltor = "/Lotus/Weapons/Tenno/Rifle/BoltoRifle";
        let cronus = "/Lotus/Weapons/Tenno/Melee/CronusSword/CronusLongSword";
        let ferrite = "/Lotus/Types/Items/MiscItems/Ferrite";
        let missing = "/Lotus/Types/Items/MiscItems/Neurode";
        let book = recipes::parse_recipe_export(&json!({
            "/Lotus/Types/Recipes/WarframeRecipes/RhinoBlueprint":{"resultType":rhino,"ingredients":[{"ItemType":ferrite,"ItemCount":2}]},
            "/Lotus/Types/Recipes/Weapons/BoltorBlueprint":{"resultType":boltor,"ingredients":[{"ItemType":missing,"ItemCount":1}]},
            "/Lotus/Types/Recipes/CronusBlueprint":{"resultType":cronus,"ingredients":[{"ItemType":ferrite,"ItemCount":2}]}
        })).unwrap();
        let snapshot = json!({"MiscItems":[{"ItemType":ferrite,"ItemCount":4}]});
        let path = std::env::temp_dir().join(format!(
            "wfhelper-roadmap-market-{}-{}.json", std::process::id(), UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, snapshot.to_string()).unwrap();
        let inventory = wfhelper_rust::Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let suggestions = foundry_suggestions(&inventory, &book, &[], &BTreeSet::from([rhino, boltor, cronus]));
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].id, rhino);
        assert_eq!(suggestions[0].action, "Acheter le schéma au Marché du jeu");
        assert_eq!(suggestions[0].blueprint_credits, Some(35000));
        assert!(!suggestions[0].ready);
    }

    #[test]
    fn roadmap_waits_for_exact_pending_components_only_if_they_cover_all_needs() {
        let book = recipes::parse_recipe_export(&json!({
            "/Lotus/CompleteBp":{"resultType":"/Lotus/Complete","ingredients":[{"ItemType":"/Lotus/Part","ItemCount":2}]},
            "/Lotus/ShortBp":{"resultType":"/Lotus/Short","ingredients":[{"ItemType":"/Lotus/Part","ItemCount":3}]},
            "/Lotus/OtherBp":{"resultType":"/Lotus/Other","ingredients":[{"ItemType":"/Lotus/OtherPart","ItemCount":1}]},
            "/Lotus/PartBp":{"resultType":"/Lotus/Part","num":2,"ingredients":[]}
        })).unwrap();
        let snapshot = json!({
            "Recipes":[{"ItemType":"/Lotus/CompleteBp","ItemCount":1},{"ItemType":"/Lotus/ShortBp","ItemCount":1},{"ItemType":"/Lotus/OtherBp","ItemCount":1}],
            "PendingRecipes":[{"ItemType":"/Lotus/PartBp","CompletionDate":"2090-10-10T00:00:00Z"}]
        });
        let path = std::env::temp_dir().join(format!(
            "wfhelper-roadmap-pending-{}-{}.json", std::process::id(), UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, snapshot.to_string()).unwrap();
        let inventory = wfhelper_rust::Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let suggestions = foundry_suggestions(&inventory, &book, &[], &BTreeSet::from(["/Lotus/Complete", "/Lotus/Short", "/Lotus/Other"]));
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].id, "/Lotus/Complete");
        assert_eq!(suggestions[0].action, "Attendre les composants");
        assert_eq!(suggestions[0].foundry_state, Some("waiting"));
        assert!(!suggestions[0].ready);
    }

    #[test]
    fn objective_readiness_reserves_ready_goals_from_shared_stock_in_pin_order() {
        let book = recipes::parse_recipe_export(&json!({
            "/BpA":{"resultType":"/A","ingredients":[{"ItemType":"/Ore","ItemCount":2}],"buildPrice":10},
            "/BpB":{"resultType":"/B","ingredients":[{"ItemType":"/Ore","ItemCount":2}],"buildPrice":20},
            "/BpC":{"resultType":"/C","ingredients":[{"ItemType":"/A","ItemCount":1}],"buildPrice":30}
        })).unwrap();
        let snapshot = json!({"Recipes":[{"ItemType":"/BpA","ItemCount":1},{"ItemType":"/BpB","ItemCount":1},{"ItemType":"/BpC","ItemCount":1}],
            "MiscItems":[{"ItemType":"/Ore","ItemCount":2}]});
        let path = std::env::temp_dir().join(format!(
            "wfhelper-objective-order-{}-{}.json", std::process::id(), UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, snapshot.to_string()).unwrap();
        let inventory = wfhelper_rust::Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let plan = objective_materials(&["/B".into(), "/A".into(), "/C".into()], &[], &inventory, &book, true);
        assert_eq!(plan.goals[0].id, "/B");
        assert_eq!(plan.goals[0].state, "ready");
        assert_eq!(plan.goals[1].state, "materials");
        assert_eq!(plan.goals[1].completeness, Some(0.5));
        assert_eq!(plan.goals[2].state, "materials");
        assert_eq!(plan.requirements.iter().find(|row| row.id == "/Ore").unwrap().missing, "4");
    }

    #[test]
    fn mastery_rank_projection_conserves_banked_tests_at_legendary_boundaries() {
        assert_eq!(covered_mastery_rank(2_249_999), 29);
        assert_eq!(covered_mastery_rank(2_250_000), 30);
        assert_eq!(covered_mastery_rank(2_397_499), 30);
        assert_eq!(covered_mastery_rank(2_397_500), 31);
        assert_eq!(projected_mastery_rank(Some(29), Some(2_250_000), 147_500), Some(31));
        assert_eq!(projected_mastery_rank(Some(31), Some(2_250_000), 0), Some(31));
        assert_eq!(projected_mastery_rank(Some(29), None, 147_500), None);
        assert_eq!(projected_mastery_rank(Some(29), Some(u64::MAX), 1), None);
    }

    #[test]
    fn platinum_route_keeps_exact_missing_parts_for_only_eligible_equipment() {
        let rhino = "/Lotus/Powersuits/Rhino/RhinoPrime";
        let helmet = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint";
        let snapshot = json!({"Recipes":[
            {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeBlueprint","ItemCount":1},
            {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisBlueprint","ItemCount":1},
            {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeSystemsBlueprint","ItemCount":1}
        ]});
        let path = std::env::temp_dir().join(format!(
            "wfhelper-platinum-{}-{}.json",
            std::process::id(),
            UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, snapshot.to_string()).unwrap();
        let inventory = wfhelper_rust::Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let routes = platinum_routes(&inventory, &BTreeMap::from([(rhino, Some(3600))]), None, None);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].id, rhino);
        assert_eq!(routes[0].xp, Some(3600));
        assert_eq!(routes[0].parts.len(), 1);
        assert_eq!(routes[0].parts[0].id, helmet);
        assert_eq!(routes[0].parts[0].missing, 1);
        assert_eq!(routes[0].resources.len(), 1);
        assert_eq!(routes[0].resources[0].id, "/Lotus/Types/Items/MiscItems/OrokinCell");
        assert_eq!(routes[0].resources[0].missing, 3);
        assert!(platinum_routes(&inventory, &BTreeMap::new(), None, None).is_empty());
    }

    #[test]
    fn matched_link_and_blueprint_still_need_two_built_pistols() {
        let pair = "/Lotus/Weapons/Tenno/Akimbo/PrimeAkimboShotGun";
        let pistol = "/Lotus/Weapons/Tenno/Pistol/BroncoPrime";
        let path = std::env::temp_dir().join(format!(
            "wfhelper-pair-{}-{}.json", std::process::id(), UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let targets = BTreeMap::from([(pair, Some(3000))]);
        for held in 0..=2 {
            let snapshot = json!({
                "Recipes":[{"ItemType":"/Lotus/Types/Recipes/Weapons/AkbroncoPrimeBlueprint","ItemCount":1}],
                "MiscItems":[{"ItemType":"/Lotus/Types/Recipes/Weapons/WeaponParts/AkbroncoPrimeLink","ItemCount":1}],
                "Pistols":vec![json!({"ItemType":pistol,"XP":0});held],
            });
            std::fs::write(&path, snapshot.to_string()).unwrap();
            let inventory = wfhelper_rust::Inventory::load(&path, None).unwrap().unwrap();
            std::fs::remove_file(&path).unwrap();
            let rows = platinum_routes(&inventory, &targets, None, None);
            if held == 2 {
                assert!(rows.is_empty());
            } else {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].parts.len(), 1);
                assert_eq!(rows[0].parts[0].id, pistol);
                assert!(rows[0].parts[0].outside_set);
                assert_eq!(rows[0].parts[0].missing, 2 - held as u64);
            }
        }
    }

    #[test]
    fn platinum_route_includes_vandal_sets_and_skips_parts_already_in_foundry() {
        let dera = "/Lotus/Weapons/ClanTech/Energy/DeraVandal";
        let stock = "/Lotus/Types/Recipes/Weapons/WeaponParts/DeraVandalStock";
        let rhino = "/Lotus/Powersuits/Rhino/RhinoPrime";
        let helmet = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint";
        let snapshot = json!({
            "Recipes":[
                {"ItemType":"/Lotus/Types/Recipes/Weapons/DeraVandalBlueprint","ItemCount":1},
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeBlueprint","ItemCount":1},
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisBlueprint","ItemCount":1},
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeSystemsBlueprint","ItemCount":1}
            ],
            "MiscItems":[
                {"ItemType":"/Lotus/Types/Recipes/Weapons/WeaponParts/DeraVandalBarrel","ItemCount":1},
                {"ItemType":"/Lotus/Types/Recipes/Weapons/WeaponParts/DeraVandalReceiver","ItemCount":1},
                {"ItemType":"/Lotus/Types/Recipes/Weapons/WeaponParts/BratonVandalStock","ItemCount":9}
            ],
            "PendingRecipes":[{"ItemType":helmet}]
        });
        let path = std::env::temp_dir().join(format!(
            "wfhelper-platinum-vandal-{}-{}.json", std::process::id(), UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, snapshot.to_string()).unwrap();
        let inventory = wfhelper_rust::Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let routes = platinum_routes(&inventory, &BTreeMap::from([(dera, Some(3000)), (rhino, Some(6000))]), None, None);
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].id, dera);
        assert_eq!(routes[0].category, "Principales");
        assert_eq!(routes[0].xp, Some(3000));
        assert_eq!(routes[0].parts.len(), 1);
        assert_eq!(routes[0].parts[0].id, stock);
        assert_eq!(routes[0].parts[0].missing, 1);
    }

    #[test]
    fn platinum_route_quotes_whole_trades_and_ignores_already_crafted_components() {
        let rhino = "/Lotus/Powersuits/Rhino/RhinoPrime";
        let helmet = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint";
        let chassis = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisBlueprint";
        let chassis_crafted = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeChassisComponent";
        let hek = "/Lotus/Weapons/Syndicates/SteelMeridian/LongGuns/SMHek";
        let regular_hek = "/Lotus/Weapons/Grineer/LongGuns/GrineerShotgun/GrineerShotgun";
        let snapshot = json!({
            "Recipes":[
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeBlueprint","ItemCount":1},
                {"ItemType":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeSystemsBlueprint","ItemCount":1}
            ],
            "MiscItems":[{"ItemType": chassis_crafted, "ItemCount":1}]
        });
        let book = recipes::parse_recipe_export(&json!({
            (chassis):{"resultType":chassis_crafted,"ingredients":[],"buildPrice":15000}
        })).unwrap();
        let path = std::env::temp_dir().join(format!(
            "wfhelper-platinum-direct-{}-{}.json", std::process::id(), UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, snapshot.to_string()).unwrap();
        let inventory = wfhelper_rust::Inventory::load(&path, None).unwrap().unwrap();
        std::fs::remove_file(path).unwrap();
        let routes = platinum_routes(&inventory, &BTreeMap::from([(rhino, Some(6000)), (hek, None), (regular_hek, Some(3000))]), Some(&book), None);
        assert_eq!(routes.len(), 2);
        let heks = routes.iter().find(|row| row.id == hek).unwrap();
        assert!(heks.direct && heks.parts.is_empty());
        assert_eq!(heks.xp, Some(3000));
        assert_eq!(heks.category, "Principales");
        let rhinos = routes.iter().find(|row| row.id == rhino).unwrap();
        assert!(!rhinos.direct);
        assert_eq!(rhinos.parts.iter().map(|part| part.id).collect::<Vec<_>>(), [helmet]);
        let offline = platinum_routes(&inventory, &BTreeMap::from([(rhino, Some(6000))]), None, None);
        assert_eq!(offline[0].parts.iter().map(|part| part.id).collect::<Vec<_>>(), [helmet],
            "a built chassis must not be priced again before the recipe cache loads");
        let parts = crate::inventory_sets::mastery_parts(&inventory, Some(&book));
        assert_eq!(parts[rhino].built, 1, "the crafted chassis counts, the held blueprints do not");
        assert!(!parts.contains_key(regular_hek));
    }

    #[test]
    fn native_incarnons_are_bundled_without_inventory_or_network() {
        let rows = incarnon::project(&Value::Null, Some(&OFFLINE_INCARNON_CATALOG), &[]);
        let mut names: Vec<_> = rows.iter()
            .filter(|item| item.kind == incarnon::IncarnonKind::Native)
            .map(|item| item.name.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["Felarx", "Innodem", "Laetum", "Onos", "Phenmor", "Praedos", "Ruvox", "Thalys"]);
        let laetum = rows.iter().find(|item| item.name == "Laetum").unwrap();
        assert_eq!(laetum.slot, Some(incarnon::IncarnonSlot::Secondary));
        assert!(!laetum.unlocked && !laetum.ownership_known);
    }

    #[test]
    fn offline_incarnons_join_inventory_adapters_variants_and_native_blueprints() {
        let rows = incarnon::project(&json!({
            "LongGuns":[
                {"ItemType":"/Lotus/Weapons/Tenno/Rifle/BratonPrime","Features":512},
                {"ItemType":"/Lotus/Weapons/ClanTech/Chemical/FlameThrowerWraith"},
            ],
            "Pistols":[], "Melee":[],
            "MiscItems":[{"ItemType":"/Lotus/Types/Items/MiscItems/IncarnonAdapters/Primary/ToridIncarnonUnlocker","ItemCount":2}],
            "EvolutionProgress":[{"ItemType":"/Lotus/Weapons/Tenno/Rifle/BratonPrime","Rank":3}],
            "Recipes":[{"ItemType":"/Lotus/Types/Recipes/Weapons/Evolving/ZarimanHeavyPistolBlueprint","ItemCount":1}],
        }), Some(&OFFLINE_INCARNON_CATALOG), &[]);
        assert_eq!(rows.iter().filter(|row| row.name == "Braton").count(), 1);
        assert!(rows.iter().find(|row| row.name == "Braton").is_some_and(|row|
            row.unlocked && row.weapon_owned && row.evolution == Some(4) && row.circuit_weeks.is_none()));
        assert!(rows.iter().find(|row| row.name == "Torid").is_some_and(|row|
            row.adapter_count == 2 && row.ownership_known && !row.weapon_owned));
        assert!(rows.iter().find(|row| row.name == "Laetum").is_some_and(|row|
            row.blueprint_owned && !row.unlocked));
        assert!(!rows.iter().any(|row| row.name.ends_with("Unlocker") || row.name == "BratonPrime"));
    }

    #[test]
    fn venari_variants_are_separate_companions_and_credit_account_xp_once_each() {
        let venari = "/Lotus/Powersuits/Khora/Kavat/KhoraKavatPowerSuit";
        let prime = "/Lotus/Powersuits/Khora/Kavat/KhoraPrimeKavatPowerSuit";
        let other = "/Lotus/Powersuits/Khora/Kavat/UnrelatedPowerSuit";
        let snapshot = json!({
            "XPInfo": [
                { "ItemType": venari, "XP": 900000 },
                { "ItemType": venari, "XP": 160000 },
                { "ItemType": prime, "XP": 900000 },
                { "ItemType": other, "XP": 900000 }
            ]
        });
        for id in [venari, prime] {
            assert!(masterable_ids().any(|entry| entry == id));
            assert_eq!(category(id, None), "Compagnons");
            assert_eq!(category(id, Some("Suits")), "Compagnons");
            assert_eq!(
                untracked_mastery_xp(crate::inventory_sets::equipment_status(id), true),
                (Some(30), Some(6000))
            );
        }
        assert_eq!(category(other, None), "Warframes");
        assert!(!masterable_ids().any(|entry| entry == other));
        let tracked = mastery::tracked_with_catalog(&snapshot, |id| {
            let status = crate::inventory_sets::equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        let observed = observed_account_xp(&tracked, &completion::project(&snapshot, None));
        assert_eq!(observed, Some(12_000));
    }

    #[test]
    fn sentinel_weapons_remain_in_collection_and_history_at_weapon_rate() {
        let sweeper = "/Lotus/Types/Sentinels/SentinelWeapons/SentShotgun";
        let cryotra = "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetComponents/CryoxionWeapon";
        let prime = "/Lotus/Types/Sentinels/SentinelWeapons/PrimeSentShotgun";
        let carrier = "/Lotus/Types/Sentinels/SentinelPowersuits/CarrierPowerSuit";
        let inventory = json!({
            "SentinelWeapons":[{"ItemType":cryotra, "XP":242000}],
            "Sentinels":[{"ItemType":carrier,"XP":900000}],
            "XPInfo":[{"ItemType":sweeper,"XP":450000}]
        });
        for id in [sweeper, cryotra, prime] {
            assert_eq!(masterable_ids().filter(|entry| *entry == id).count(), 1);
            assert_eq!(category(id, None), "Compagnons");
        }
        assert_eq!(mastery_equipment_status(prime).prime, Some(true));
        assert_eq!(mastery_equipment_status(prime).vaulted, Some(true));
        assert_eq!(untracked_mastery_xp(mastery_equipment_status(prime), true), (Some(30), Some(3000)));
        let rows = mastery::tracked_with_catalog(&inventory, |id| {
            let status = mastery_equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        let find = |id| rows.iter().find(|row| row.item_type == id).unwrap();
        assert_eq!((find(sweeper).owned, find(sweeper).mastery_xp), (false, Some(3000)));
        assert_eq!((find(cryotra).owned, find(cryotra).mastery_xp), (true, Some(2200)));
        assert_eq!(find(carrier).mastery_xp, Some(6000));
        assert_eq!(observed_account_xp(&rows, &completion::project(&inventory, None)), Some(11200));
        let candidates = roadmap::owned_candidates(&inventory, &rows);
        assert!(candidates.iter().any(|row| row.item_type == cryotra && row.remaining_xp == Some(800)));
    }

    #[test]
    fn deimos_companions_earn_mastery_after_gilding_and_keep_historical_credit() {
        let panzer = "/Lotus/Types/Friendly/Pets/CreaturePets/ArmoredInfestedCatbrowPetPowerSuit";
        let medjay = "/Lotus/Types/Friendly/Pets/CreaturePets/MedjayPredatorKubrowPetPowerSuit";
        let pharaoh = "/Lotus/Types/Friendly/Pets/CreaturePets/PharaohPredatorKubrowPetPowerSuit";
        let antigen = "/Lotus/Types/Friendly/Pets/CreaturePets/CreaturePetParts/Deimos/InfestedCritterAntigenB";
        let inventory = json!({
            "KubrowPets":[
                {"ItemType":panzer, "XP":900000, "Features":8, "ModularParts":[antigen]},
                {"ItemType":medjay, "XP":900000, "Features":0, "Mastered":true, "ModularParts":[antigen]},
                {"ItemType":pharaoh, "XP":900000, "Features":0, "ModularParts":[antigen]}
            ],
            "XPInfo":[{"ItemType":pharaoh, "XP":900000}]
        });
        let rows = mastery::tracked_with_catalog(&inventory, |id| {
            let status = mastery_equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        assert_eq!(rows.len(), 3);
        let summary = |id| {
            let row = rows.iter().find(|row| row.item_type == id).unwrap();
            (row.current_rank, row.mastery_xp, row.needs_gilding)
        };
        assert_eq!(summary(panzer), (Some(30), Some(6000), false));
        assert_eq!(summary(medjay), (Some(0), Some(0), true));
        assert_eq!(summary(pharaoh), (Some(0), Some(6000), false));
        assert_eq!(observed_account_xp(&rows, &completion::project(&inventory, None)), Some(12_000));
        let candidates = roadmap::owned_candidates(&inventory, &rows);
        let routes = roadmap::recommend(&candidates);
        assert_eq!(routes.easy.len(), 1);
        assert_eq!((routes.easy[0].item_type, routes.easy[0].remaining_xp), (medjay, Some(6000)));
        assert_eq!(routes.easy[0].access, Some(roadmap::Access::Gild));
        let sold = json!({"XPInfo":[{"ItemType":panzer, "XP":484000}]});
        let sold = mastery::tracked(&sold);
        assert_eq!((sold[0].owned, sold[0].mastery_rank, sold[0].mastery_xp),
            (false, Some(22), Some(4400)));
    }

    #[test]
    fn sold_hound_weapons_keep_weapon_credit_alongside_companion_models() {
        let akaten = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetMeleeWeaponPS";
        let lacerten = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetMeleeWeaponIS";
        let head = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadA";
        let snapshot = json!({"XPInfo":[
            {"ItemType":akaten, "XP":450000},
            {"ItemType":lacerten, "XP":242000},
            {"ItemType":head, "XP":900000}
        ]});
        let rows = mastery::tracked_with_catalog(&snapshot, |id| {
            let status = mastery_equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        let find = |id| rows.iter().find(|row| row.item_type == id).unwrap();
        assert_eq!((find(akaten).owned, find(akaten).mastery_rank, find(akaten).mastery_xp),
            (false, Some(30), Some(3000)));
        assert_eq!((find(lacerten).mastery_rank, find(lacerten).mastery_xp), (Some(22), Some(2200)));
        assert_eq!(find(head).mastery_xp, Some(6000));
        assert_eq!(observed_account_xp(&rows, &completion::project(&snapshot, None)), Some(11200));
        assert!(masterable_ids().any(|id| id == akaten));
        assert_eq!(category(akaten, None), "Compagnons");
    }

    #[test]
    fn k_drive_decks_use_suit_credit_in_collection_and_account_progress() {
        let flatbelly = "/Lotus/Types/Vehicles/Hoverboard/HoverboardParts/PartComponents/HoverboardCorpusA/HoverboardCorpusADeck";
        let bad_baby = "/Lotus/Types/Vehicles/Hoverboard/HoverboardParts/PartComponents/HoverboardSolarisA/HoverboardSolarisADeck";
        let grip = "/Lotus/Fixture/Grip";
        let chassis = "/Lotus/Fixture/HoverboardChassis";
        let snapshot = json!({
            "Hoverboards":[{"ItemType":chassis, "ModularParts":[grip,bad_baby], "XP":400000}],
            "XPInfo":[{"ItemType":flatbelly, "XP":484000}]
        });
        let tracked = mastery::tracked_with_catalog(&snapshot, |id| {
            let status = mastery_equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        assert_eq!(tracked.len(), 2);
        let find = |id| tracked.iter().find(|row| row.item_type == id).unwrap();
        assert_eq!((find(flatbelly).owned, find(flatbelly).mastery_rank, find(flatbelly).mastery_xp),
            (false, Some(22), Some(4400)));
        assert_eq!((find(bad_baby).owned, find(bad_baby).mastery_xp, find(bad_baby).needs_gilding),
            (true, Some(4000), false));
        assert_eq!(observed_account_xp(&tracked, &completion::project(&snapshot, None)), Some(8400));
        assert!(masterable_ids().any(|id| id == bad_baby));
        assert_eq!(category(bad_baby, None), "Autres");
        assert_eq!(untracked_mastery_xp(mastery_equipment_status(bad_baby), true), (Some(30), Some(6000)));
        let routes = roadmap::owned_candidates(&snapshot, &tracked);
        assert_eq!((routes[0].item_type, routes[0].remaining_xp), (bad_baby, Some(2000)));
    }

    #[test]
    fn account_credit_and_collection_identity_for_plexus_and_vinquibus() {
        let melee = "/Lotus/Weapons/Tenno/Bayonet/TnBayonetMeleeWeapon";
        let snapshot = json!({
            "Melee":[{"ItemType":melee,"XP":0}],
            "XPInfo":[
                {"ItemType":"/Lotus/Types/Game/CrewShip/RailJack/DefaultHarness","XP":900000},
                {"ItemType":mastery::VINQUIBUS_ID,"XP":450000}
            ]
        });
        let tracked = mastery::tracked_with_catalog(&snapshot, |id| {
            let status = mastery_equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        assert_eq!(tracked.len(), 2);
        assert!(masterable_ids().any(|id| id == mastery::PLEXUS_ID));
        assert_eq!(mastery_item_name(tracked[0].item_type), "Plexus");
        assert_eq!(category(tracked[0].item_type, None), "Compagnons");
        assert_eq!(mastery_item_name(tracked[1].item_type), "Vinquibus");
        assert_eq!(category(tracked[1].item_type, Some("Melee")), "Principales");
        assert_eq!(observed_account_xp(&tracked, &completion::project(&snapshot, None)), Some(9000));
        assert!(roadmap::recommend(&roadmap::owned_candidates(&snapshot, &tracked)).easy.is_empty());
    }

    #[test]
    fn observed_account_xp_uses_the_bundled_zaw_blade_and_ignores_its_chassis() {
        let chassis = "/Lotus/Fixture/ZawChassis";
        let blade = "/Lotus/Weapons/Ostron/Melee/ModularMelee02/Tip/TipEleven";
        let other_blade = "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipSix";
        let inventory = json!({"Melee":[
            {"ItemType":chassis, "ModularParts":[blade], "XP":450000, "Features":8},
            {"ItemType":"/Lotus/Fixture/AnotherZawChassis", "ModularParts":[other_blade], "XP":450000}
        ]});
        let rows = mastery::tracked_with_catalog(&inventory, |id| {
            let status = mastery_equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        assert_eq!(rows.len(), 2);
        assert!(masterable_ids().any(|id| id == blade));
        assert_eq!(category(blade, None), "Mêlée");
        assert!(rows.iter().any(|row| row.item_type == blade && row.owned && row.mastery_rank == Some(30)));
        assert!(rows.iter().all(|row| row.item_type != chassis));
        assert_eq!(observed_account_xp(&rows, &completion::project(&inventory, None)), Some(3000));
    }

    #[test]
    fn modular_weapons_credit_only_their_prisms_or_chambers_and_stay_on_the_roadmap() {
        let amp = "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/OperatorTrainingAmpWeapon";
        let mote = "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/SentAmpTrainingBarrel";
        let brace = "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/SentAmpTrainingGrip";
        let kitgun = "/Lotus/Weapons/SolarisUnited/Primary/LotusModularPrimaryBeam";
        let vermisplicer = "/Lotus/Weapons/Infested/Pistols/InfKitGun/Barrels/InfBarrelBeam/InfModularBarrelBeamPart";
        let sporelacer = "/Lotus/Weapons/Infested/Pistols/InfKitGun/Barrels/InfBarrelEgg/InfModularBarrelEggPart";
        let sirocco = "/Lotus/Weapons/Operator/Pistols/DrifterPistol/DrifterPistolPlayerWeapon";
        let snapshot = json!({
            "OperatorAmps": [
                {"ItemType":amp,"ModularParts":[brace,mote],"XP":450000,"Features":1,"Mastered":true},
                {"ItemType":sirocco,"XP":450000,"Features":1}
            ],
            "LongGuns":[{"ItemType":kitgun,"ModularParts":[vermisplicer],"XP":50000,"Features":8}],
            "Pistols":[{"ItemType":"/Lotus/KitgunFixture","ModularParts":[vermisplicer],"XP":405000,"Features":1}],
            "XPInfo":[{"ItemType":sporelacer,"XP":450000}]
        });
        let tracked = mastery::tracked_with_catalog(&snapshot, |id| {
            let status = crate::inventory_sets::equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        let item = |id| tracked.iter().find(|row| row.item_type == id).unwrap();
        assert!(masterable_ids().any(|id| id == mote));
        assert_eq!(item(mote).mastery_xp, Some(0));
        assert_eq!(item(vermisplicer).mastery_xp, Some(1000));
        assert_eq!(item(sporelacer).mastery_xp, Some(3000));
        assert_eq!(item(sirocco).mastery_xp, Some(3000));
        assert!(!tracked.iter().any(|row| [amp, kitgun, brace, "/Lotus/KitgunFixture"].contains(&row.item_type)));
        assert_eq!(observed_account_xp(&tracked, &completion::project(&snapshot, None)), Some(7000));
        let routes = roadmap::owned_candidates(&snapshot, &tracked);
        assert!(routes.iter().any(|row| row.item_type == mote && row.access == Some(roadmap::Access::Gild) && row.remaining_xp == Some(3000)));
        assert!(routes.iter().any(|row| row.item_type == vermisplicer && row.access == Some(roadmap::Access::Owned) && row.remaining_xp == Some(2000)));
    }

    #[test]
    fn observed_account_xp_counts_modular_companion_heads_once() {
        let moa = "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetHeadLambeo";
        let hound = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadA";
        let suit = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetAPowerSuit";
        let snapshot = json!({
            "MoaPets": [
                {"ItemType":"/Lotus/Types/Friendly/Pets/MoaPets/MoaPetPowerSuit", "ModularParts":[moa], "XP":900000, "Features":8},
                {"ItemType":suit, "XP":900000, "Features":8},
                {"ItemType":suit, "XP":900000, "Features":8}
            ],
            "XPInfo":[{"ItemType":hound,"XP":900000}]
        });
        let tracked = mastery::tracked_with_catalog(&snapshot, |id| {
            let status = crate::inventory_sets::equipment_status(id);
            (status.mastery_cap, status.mastery_xp_per_rank)
        });
        assert!(tracked.iter().any(|entry| entry.item_type == moa && entry.owned));
        assert!(tracked.iter().any(|entry| entry.item_type == hound && entry.owned));
        assert!(!tracked.iter().any(|entry| entry.item_type == suit));
        assert_eq!(observed_account_xp(&tracked, &completion::project(&snapshot, None)), Some(12_000));
    }

    #[test]
    fn account_mastery_uses_observed_xp_without_overriding_the_earned_rank_or_exported_total() {
        let frame = "/Lotus/Powersuits/Excalibur/Excalibur";
        let inventory = json!({
            "PlayerLevel": 2,
            "XPInfo": [{ "ItemType": frame, "XP": 1000000 }],
            "Missions": [
                { "Tag": "SolNode27", "Completes": 1 },
                { "Tag": "EarthToVenusJunction", "Completes": 2, "Tier": 1 },
                { "Tag": "EarthToVenusJunction", "Tier": 1 },
                { "Tag": "SolNodeUnknownTier", "Tier": 2 }
            ],
            "PlayerSkills": { "LPS_GUNNERY": 3, "LPP_SPACE": 99999 }
        });
        let tracked = mastery::tracked_with_catalog(&inventory, |_| (Some(30), Some(200)));
        let regions = completion::parse_regions(&json!({
            "SolNode27": { "masteryExp": 24 },
            "EarthToVenusJunction": { "missionType": "MT_JUNCTION", "masteryExp": 0 },
            "SolNodeUnknownTier": { "masteryExp": 100 }
        })).unwrap();
        let complete = completion::project(&inventory, Some(&regions));
        let observed = observed_account_xp(&tracked, &complete);
        assert_eq!(observed, Some(12_524));

        let account = account_progress(&inventory, observed).unwrap();
        assert_eq!(account.rank, Some(2));
        assert_eq!(account.observed_xp, Some(12_524));
        assert_eq!(account.total_xp, None);
        assert_eq!(account.progress, None);
        assert_eq!(account.test_ready, None);

        let ready = account_progress(&json!({"PlayerLevel": 1}), observed).unwrap();
        assert_eq!(ready.test_ready, Some(true));
        let undercount = account_progress(&json!({"PlayerLevel": 36}), observed).unwrap();
        assert_eq!(undercount.rank, Some(36));
        assert_eq!(undercount.xp_into_rank, None);
        assert_eq!(undercount.test_ready, None);

        let exact = account_progress(&json!({"PlayerLevel": 2, "TotalMasteryXP": 12000}), observed).unwrap();
        assert_eq!(exact.total_xp, Some(12_000));
        assert_eq!(exact.observed_xp, None);
        assert_eq!(exact.xp_into_rank, Some(2_000));
        assert_eq!(exact.test_ready, Some(false));
    }

    #[test]
    fn account_completion_counts_unique_mastery_nodes_and_preserves_missing_fields() {
        let regions = json!({
            "SolNode1": { "masteryExp": 42 },
            "SolNode2": { "masteryExp": 21 },
            "SolNode3": { "masteryExp": 0 },
            "SolNodeJunction": { "missionType": "MT_JUNCTION", "masteryExp": 0 }
        });
        let inventory = json!({
            "Missions": [
                { "Tag": "SolNode1", "Completes": 4 },
                { "Tag": "SolNode1", "Tier": 1 },
                { "Tag": "SolNode1", "Tier": 1 },
                { "Tag": "SolNode2", "Completes": 0 },
                { "Tag": "SolNode3", "Completes": 2 },
                { "Tag": "SolNodeJunction", "Tier": 1 }
            ],
            "PlayerSkills": {
                "LPS_PILOTING": 12, "LPS_GUNNERY": 0,
                "LPS_DRIFT_COMBAT": "4", "LPP_DRIFT_INTRINSICS": 30
            }
        });
        let regions = completion::parse_regions(&regions).unwrap();
        let complete = serde_json::to_value(completion::project(&inventory, Some(&regions))).unwrap();
        assert_eq!(complete["nodes"], json!({ "done": 1, "total": 2 }));
        assert_eq!(complete["steel_nodes"], json!({ "done": 1, "total": 2 }));
        assert_eq!(complete["junctions"], json!({ "done": 1, "total": 1 }));
        assert_eq!(complete["steel_junctions"], json!({ "done": 1, "total": 1 }));
        assert_eq!(complete["railjack"], json!({ "done": 10, "total": 20 }));
        assert_eq!(complete["drifter"], json!({ "done": 4, "total": 10 }));

        let absent = serde_json::to_value(completion::project(&json!({}), Some(&regions))).unwrap();
        assert_eq!(absent["nodes"], json!({ "done": null, "total": 2 }));
        assert!(absent["railjack"].is_null());
        let empty = serde_json::to_value(completion::project(&json!({"Missions": []}), Some(&regions))).unwrap();
        assert_eq!(empty["nodes"], json!({ "done": 0, "total": 2 }));
        let no_catalog = serde_json::to_value(completion::project(&inventory, None)).unwrap();
        assert!(no_catalog["nodes"].is_null());
        assert_eq!(no_catalog["drifter"], json!({ "done": 4, "total": 10 }));
    }

    #[test]
    fn equipment_details_keep_exact_variants_and_pending_schematic_rules() {
        let book = recipes::parse_recipe_export(&json!({
            "/BpNormal": {"resultType":"/Normal","ingredients":[{"ItemType":"/Ore","ItemCount":5}],"buildPrice":100},
            "/BpReusable": {"resultType":"/Normal","ingredients":[],"consumeOnUse":false},
            "/BpPrime": {"resultType":"/NormalPrime","ingredients":[]}
        })).unwrap();
        let held = recipes::Counts::from([
            ("/BpNormal".into(), 1),
            ("/BpReusable".into(), 1),
            ("/Ore".into(), 2),
        ]);
        let pending = recipes::Counts::from([("/BpNormal".into(), 1), ("/BpReusable".into(), 1)]);
        let rows = equipment_recipes("/Normal", &book, Some(&(held, pending)));
        assert_eq!(
            rows.iter()
                .map(|row| row.blueprint.as_str())
                .collect::<Vec<_>>(),
            ["/BpNormal", "/BpReusable"]
        );
        assert_eq!(rows[0].materials[0].available.as_deref(), Some("0"));
        assert_eq!(rows[0].materials[1].available.as_deref(), Some("2"));
        assert_eq!(rows[1].materials[0].available.as_deref(), Some("1"));
        assert!(equipment_recipes("/Normal", &book, None)[0]
            .materials
            .iter()
            .all(|row| row.available.is_none()));
    }

    #[test]
    fn acquisition_uses_exact_recipe_links_and_purchase_prices() {
        let recipes = json!({
            "/MagPlan": {"resultType":"/Mag","ingredients":[],"creditsCost":25000,"buildPrice":100},
            "/MagAlt": {"resultType":"/Mag","ingredients":[],"creditsCost":50000},
            "/DeraPlan": {"resultType":"/Dera","ingredients":[],"creditsCost":12000,"excludeFromMarket":true},
            "/AshPrimePlan": {"resultType":"/AshPrime","ingredients":[],"creditsCost":15000,"excludeFromMarket":true},
            "/UncertainPlan": {"resultType":"/Uncertain","ingredients":[],"buildPrice":3000}
        });
        let dojo =
            json!({"research":{"/DeraPlan":{"price":100,"replicatePrice":15000}, "/AshPrime":{}}});
        let result = acquisition_sources(&recipes, &dojo, |_| true).unwrap();
        assert_eq!(
            result.keys().copied().collect::<Vec<_>>(),
            ["/Dera", "/Mag"]
        );
        assert_eq!(result["/Mag"].market_credits, Some(25000));
        assert!(!result["/Mag"].dojo);
        assert_eq!(result["/Dera"].dojo_credits, Some(15000));
        assert!(!result["/Dera"].market);
    }

    #[test]
    fn bundled_acquisition_preserves_exact_sources_and_owned_blueprint_links() {
        let (fallback, notice) = select_acquisition_catalog(Err("hors ligne".to_owned()));
        assert!(notice.unwrap().contains("Sources d’acquisition embarquées"));
        let mag = "/Lotus/Powersuits/Mag/Mag";
        let dera = "/Lotus/Weapons/ClanTech/Energy/EnergyRifle";
        let ash_prime = "/Lotus/Powersuits/Ninja/AshPrime";
        let mag_blueprint = "/Lotus/Types/Recipes/WarframeRecipes/MagBlueprint";
        let dera_blueprint = "/Lotus/Weapons/ClanTech/Energy/EnergyRifleBlueprint";
        assert_eq!(fallback.by_product[mag].market_credits, Some(25000));
        assert!(!fallback.by_product[mag].dojo);
        assert_eq!(fallback.by_product[dera].dojo_credits, Some(15000));
        assert!(!fallback.by_product[dera].market);
        assert!(!fallback.by_product.contains_key(ash_prime));
        assert_eq!(fallback.by_blueprint[mag_blueprint], mag);
        assert_eq!(fallback.by_blueprint[dera_blueprint], dera);
        let mut inventory = wfhelper_rust::Inventory::default();
        inventory.rows.push(("Recipes".into(), dera_blueprint.into(), 1));
        inventory.rows.push(("Recipes".into(), mag_blueprint.into(), 0));
        let offers = fallback.offers(&inventory, &BTreeSet::new(), |id| id == mag || id == dera);
        assert_eq!(offers.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), [mag]);
    }

    #[test]
    fn bundled_acquisition_suppresses_offers_for_held_alternate_blueprints() {
        let fallback = bundled_acquisition_catalog();
        let dragon_nikana = "/Lotus/Weapons/Tenno/Melee/Swords/KatanaAndWakizashi/LowKatana";
        let alternate = "/Lotus/Types/Recipes/Weapons/LowKatanaBlueprint";
        let mut inventory = wfhelper_rust::Inventory::default();
        inventory.rows.push(("Recipes".into(), alternate.into(), 1));
        assert_eq!(fallback.by_product[dragon_nikana].market_credits, Some(30000));
        assert!(fallback.offers(&inventory, &BTreeSet::new(), |id| id == dragon_nikana).is_empty());
    }

    #[test]
    fn empty_successful_acquisition_feed_selects_the_bundled_sources() {
        let recipes = json!({});
        let dojo = json!({"research":{}});
        let result = usable_acquisition_sources(&recipes, &dojo, |_| true);
        assert!(result.is_err());
        let (catalog, notice) = select_acquisition_catalog(Err(result.err().unwrap()));
        assert!(!catalog.by_product.is_empty());
        assert!(notice.unwrap().contains("embarquées"));
    }

    #[test]
    fn incomplete_acquisition_feed_cannot_hide_market_or_dojo_offers() {
        let mut recipes = serde_json::Map::new();
        let mut research = serde_json::Map::new();
        for i in 0..101 {
            recipes.insert(format!("/MarketBlueprint{i}"),
                json!({"resultType": format!("/MarketItem{i}"), "ingredients": [], "creditsCost": 1000}));
        }
        for i in 0..61 {
            let blueprint = format!("/DojoBlueprint{i}");
            recipes.insert(blueprint.clone(),
                json!({"resultType": format!("/DojoItem{i}"), "ingredients": [], "excludeFromMarket": true}));
            research.insert(blueprint, json!({"replicatePrice": 1500}));
        }
        let recipes = Value::Object(recipes);
        let dojo = json!({"research": research});
        assert!(usable_acquisition_sources(&recipes, &dojo, |_| true).is_ok());

        let partial_dojo = json!({"research": {"/DojoBlueprint0": {"replicatePrice": 1500}}});
        let rejected = usable_acquisition_sources(&recipes, &partial_dojo, |_| true);
        let (bundled, notice) = select_acquisition_catalog(Err(rejected.err().expect("truncated Dojo must be rejected")));
        assert!(notice.unwrap().contains("Dojo"));
        assert_eq!(bundled.by_product["/Lotus/Weapons/ClanTech/Energy/EnergyRifle"].dojo_credits, Some(15000));

        let mut partial_market = recipes.as_object().unwrap().clone();
        partial_market.remove("/MarketBlueprint100");
        let partial_market = Value::Object(partial_market);
        let rejected_market = usable_acquisition_sources(&partial_market, &dojo, |_| true);
        let (bundled, notice) = select_acquisition_catalog(Err(rejected_market.err().expect("truncated Market must be rejected")));
        assert!(notice.unwrap().contains("Marché"));
        assert_eq!(bundled.by_product["/Lotus/Powersuits/Mag/Mag"].market_credits, Some(25000));
    }

    #[test]
    fn pinned_recipe_goals_deduplicate_and_share_stock_without_counting_pending_builds() {
        let book = recipes::parse_recipe_export(&json!({
            "/BpA": {"resultType": "/A", "buildPrice": 15, "ingredients": [{"ItemType": "/Ore", "ItemCount": 2}]},
            "/BpB": {"resultType": "/B", "buildPrice": 20, "ingredients": [{"ItemType": "/Ore", "ItemCount": 2}]},
            "/BpC": {"resultType": "/C", "buildPrice": 500, "ingredients": []}
        })).unwrap();
        let path = std::env::temp_dir().join(format!(
            "wfhelper-objectives-{}-{}.json",
            std::process::id(),
            UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(
            &path,
            json!({
                "RegularCredits": 30,
                "MiscItems": [{"ItemType": "/Ore", "ItemCount": 3}],
                "Recipes": [{"ItemType": "/BpA"}, {"ItemType": "/BpB"}, {"ItemType": "/BpC"}],
                "PendingRecipes": [{"ItemType": "/BpC"}]
            })
            .to_string(),
        )
        .unwrap();
        let inventory = wfhelper_rust::Inventory::load(&path, None)
            .unwrap()
            .unwrap();
        std::fs::remove_file(path).unwrap();
        let plan = objective_materials(
            &[
                "/A".into(),
                "/A".into(),
                "/B".into(),
                "/C".into(),
                "/Unmapped".into(),
            ],
            &[],
            &inventory,
            &book,
            true,
        );
        assert!(plan.error.is_none());
        let credits = serde_json::to_value(plan.credits.as_ref().unwrap()).unwrap();
        assert_eq!(credits, json!({"needed":"35","owned":"30","missing":"5","unknown_builds":"0"}));
        assert_eq!(plan.queued, ["C"]);
        assert_eq!(plan.unavailable, ["Unmapped"]);
        let ore = plan
            .requirements
            .iter()
            .find(|row| row.id == "/Ore")
            .unwrap();
        assert_eq!(
            (
                ore.needed.as_str(),
                ore.owned.as_str(),
                ore.missing.as_str()
            ),
            ("4", "3", "1")
        );
    }

    #[test]
    fn objective_credit_totals_distinguish_covered_unknown_and_partial_costs() {
        let book = recipes::parse_recipe_export(&json!({
            "/Known": {"resultType": "/A", "buildPrice": 25, "ingredients": []},
            "/Unknown": {"resultType": "/B", "ingredients": []},
        })).unwrap();
        let requirements = |goals| recipes::plan_craft_chain(
            &book, &recipes::Counts::new(), &recipes::Counts::new(), &goals,
        ).unwrap().requirements;
        let known = requirements(recipes::Counts::from([("/Known".into(), 1)]));
        let covered = objective_credits(&known, Some(25));
        assert_eq!(covered.missing.as_deref(), Some("0"));
        assert_eq!(objective_credits(&known, None).missing, None);
        let unknown = requirements(recipes::Counts::from([("/Unknown".into(), 1)]));
        let missing_price = objective_credits(&unknown, Some(100));
        assert_eq!((missing_price.needed, missing_price.missing, missing_price.unknown_builds), (None, None, "1".into()));
        let mixed = requirements(recipes::Counts::from([("/Known".into(), 1), ("/Unknown".into(), 1)]));
        let partial = objective_credits(&mixed, Some(10));
        assert_eq!(partial.needed.as_deref(), Some("25"));
        assert_eq!(partial.missing.as_deref(), Some("15"));
        assert_eq!(partial.unknown_builds, "1");
    }

    #[test]
    fn pinned_subrecipes_attribute_shared_stock_in_pin_order() {
        let book = recipes::parse_recipe_export(&json!({
            "/BpA": {"resultType": "/A", "buildPrice": 15, "ingredients": [{"ItemType": "/Part", "ItemCount": 1}]},
            "/BpB": {"resultType": "/B", "buildPrice": 20, "ingredients": [{"ItemType": "/Part", "ItemCount": 2}]},
            "/PartBp": {"resultType": "/Part", "num": 2, "consumeOnUse": false, "ingredients": [{"ItemType": "/Ore", "ItemCount": 3}]},
        })).unwrap();
        let mut inventory = wfhelper_rust::Inventory::default();
        for id in ["/BpA", "/BpB"] {
            inventory.rows.push(("Recipes".into(), id.into(), 1));
        }
        inventory.rows.push(("Recipes".into(), "/PartBp".into(), 2));
        inventory.rows.push(("MiscItems".into(), "/Ore".into(), 4));
        let pins = ["/B".into(), "/A".into()];
        let plan = objective_materials(&pins, &[], &inventory, &book, true);
        assert!(plan.error.is_none());
        assert_eq!(plan.goals.iter().map(|goal| goal.id.as_str()).collect::<Vec<_>>(), ["/B", "/A"]);
        let missing = |rows: &[Material]| -> Vec<String> {
            rows.iter().filter(|row| row.id == "/Ore").map(|row| row.missing.clone()).collect()
        };
        assert_eq!(missing(&plan.goals[0].requirements), ["0"]);
        assert_eq!(missing(&plan.goals[1].requirements), ["2"]);
        assert_eq!(missing(&plan.requirements), ["2"]);
        assert_eq!(plan.goals[0].credits.as_ref().unwrap().needed.as_deref(), Some("20"));
        assert_eq!(plan.goals[1].credits.as_ref().unwrap().unknown_builds, "1");
        let reversed = objective_materials(&["/A".into(), "/B".into()], &[], &inventory, &book, true);
        assert_eq!(missing(&reversed.goals[0].requirements), ["0"]);
        assert_eq!(missing(&reversed.goals[1].requirements), ["2"]);
        assert_eq!(missing(&reversed.requirements), ["2"]);
        assert!(reversed.goals[1].requirements.iter().all(|row| row.id != "/PartBp"));
        let shared_only = objective_materials(&pins, &[], &inventory, &book, false);
        assert_eq!(missing(&shared_only.requirements), ["2"]);
        assert!(shared_only.goals.iter().all(|goal| goal.requirements.is_empty()));
        inventory.rows.retain(|(_, id, _)| id != "/PartBp");
        let missing_reusable = objective_materials(&pins, &[], &inventory, &book, true);
        assert_eq!(missing_reusable.requirements.iter().filter(|row| row.id == "/PartBp").map(|row| row.missing.as_str()).collect::<Vec<_>>(), ["1"]);
        assert!(missing_reusable.goals.iter().all(|goal| goal.requirements.iter().any(|row| row.id == "/PartBp" && row.missing == "1")));

        inventory.rows.push(("MiscItems".into(), "/Part".into(), 1));
        inventory.rows.push(("Recipes".into(), "/PartBp".into(), 1));
        let surplus = objective_materials(&pins, &[], &inventory, &book, true);
        assert_eq!(surplus.goals[1].state, "materials", "a future batch cannot make A immediately buildable");
        assert!(missing(&surplus.goals[1].requirements).is_empty(), "A uses the surplus from B");
        assert_eq!(missing(&surplus.requirements), ["0"]);
        let total = surplus.requirements.iter().find(|row| row.id == "/Ore").unwrap();
        let assigned = surplus.goals[0].requirements.iter().find(|row| row.id == "/Ore").unwrap();
        assert_eq!((total.owned.as_str(), total.needed.as_str()), ("4", "3"));
        assert_eq!(assigned.owned, "3");
    }
}

#[tauri::command]
pub async fn mastery_snapshot(
    app: tauri::AppHandle,
    load_circuit: Option<bool>,
    load_recipes: Option<bool>,
    cached_recipes_only: Option<bool>,
    objective_ids: Option<Vec<String>>,
    load_goal_requirements: Option<bool>,
    load_acquisitions: Option<bool>,
    detail_id: Option<String>,
    load_codex: Option<bool>,
    load_completion: Option<bool>,
    load_sets: Option<bool>,
    load_relic_routes: Option<bool>,
    load_platinum_routes: Option<bool>,
    cached_roadmap: Option<bool>,
    refresh_roadmap_prices: Option<bool>,
    hide_founder: Option<bool>,
    codex_detail_id: Option<String>,
) -> Result<Snapshot, String> {
    let objective_ids = objective_ids.unwrap_or_default();
    if objective_ids.len() > 200
        || objective_ids
            .iter()
            .any(|id| id.is_empty() || id.len() > 500)
    {
        return Err("Liste d’objectifs de maîtrise hors limites.".into());
    }
    if detail_id
        .as_ref()
        .is_some_and(|id| id.is_empty() || id.len() > 500)
    {
        return Err("Identifiant d’équipement invalide.".into());
    }
    if codex_detail_id.as_ref().is_some_and(|id| id.len() > 512 || !id.starts_with("/Lotus/")) {
        return Err("Identifiant du Codex invalide.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let cached_roadmap = cached_roadmap == Some(true);
        if cached_roadmap && refresh_roadmap_prices == Some(true) {
            crate::market_view::refresh_bulk_prices(&app);
        }
        let (mut roadmap_prices, roadmap_price_warning) = if cached_roadmap {
            let (prices, warning) = crate::market_view::roadmap_prices(&app);
            (Some(prices), warning)
        } else {
            (None, None)
        };
        let included = |id: &str| include_mastery_equipment(id, hide_founder == Some(true));
        // Fetch outside the library lock only on explicit request. A signed
        // catalogue arriving during the request must win over the fallback.
        let explicit_relics = load_relic_routes == Some(true);
        let fetch_error = prepare_relic_routes(explicit_relics, || crate::reward_capture::prepare_catalog(&app));
        let (regions, completion_error) = match completion::catalog(load_completion == Some(true)) {
            Ok(regions) => (regions, None),
            Err(error) => (None, Some(error)),
        };
        let acquisitions = (load_acquisitions == Some(true)).then(|| select_acquisition_catalog(acquisition_catalog()));
        let (incarnon_catalog, circuit, mut catalog_warning) = if load_circuit == Some(true) {
            let catalog = catalog();
            let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
            let (circuit, source_warning) = crate::world_view::incarnon_circuit(now)
                .unwrap_or_else(|error| (Vec::new(), Some(error)));
            let warning = [catalog.as_ref().err().cloned(), source_warning].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            (catalog.ok(), circuit, (!warning.is_empty()).then_some(warning))
        } else { (INCARNON_CATALOG.get(), Vec::new(), None) };
        if let Some((_, Some(warning))) = &acquisitions {
            catalog_warning = Some(match catalog_warning {
                Some(previous) => format!("{previous} · {warning}"),
                None => warning.clone(),
            });
        }
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let warning = refresh_inventory(&mut library).err()
            .map(|error| format!("Inventaire local indisponible · {error}"));
        if load_recipes == Some(true) || cached_recipes_only == Some(true) {
            let recipe_load = if cached_recipes_only == Some(true) {
                crate::foundry_view::catalog(&mut library)
            } else {
                crate::foundry_view::load_mastery_recipes(&mut library)
            };
            if let Err(error) = recipe_load {
                catalog_warning = Some(match catalog_warning {
                    Some(previous) => format!("{previous} · {error}"),
                    None => error,
                });
            }
        }
        let inventory = &library.inventory;
        let snapshot = inventory.snapshot();
        let consumed_suits = upgrades::consumed_suits(snapshot);
        let subsumed = |id, name, category| {
            (category == "Warframes").then(|| upgrades::subsumed(consumed_suits.as_ref(), id, name)).flatten()
        };
        let (mut masterable, tracked) = catalogue_progress(snapshot);
        // Hiding Founders changes the visible collection, not earned account XP.
        if hide_founder == Some(true) {
            masterable.retain(|id| included(id));
        }
        let observed: BTreeMap<_, _> = inventory.rows.iter().map(|(group, id, _)| (id.as_str(), group.as_str())).collect();
        let candidates = roadmap::owned_candidates(snapshot, &tracked);
        let remaining_xp: BTreeMap<_, _> = candidates.iter().map(|item| (item.item_type, item.remaining_xp)).collect();
        let card_stock = (source_time(inventory).is_some() && warning.is_none())
            .then(|| crate::foundry_view::craft_inventory(inventory));
        let parts = if source_time(inventory).is_some() && warning.is_none() {
            crate::inventory_sets::mastery_parts(inventory, library.recipes.as_ref())
        } else {
            BTreeMap::new()
        };
        let mut collection: Vec<_> = tracked.iter().filter(|item| included(item.item_type)).map(|item| {
            let presentation = crate::item_catalog::presentation(item.item_type);
            let crate::inventory_sets::EquipmentStatus { prime, vaulted, mastery_required, mastery_xp_per_rank, .. } =
                mastery_equipment_status(item.item_type);
            Equipment {
            name: mastery_item_name(item.item_type).into(),
            id: item.item_type.into(),
            image: presentation.image,
            fallback_image: presentation.fallback_image,
            category: category(item.item_type, observed.get(item.item_type).copied()),
            owned: Some(item.owned),
            current: item.current_rank,
            mastered: matches!((item.mastery_rank, item.max_rank), (Some(rank), Some(max)) if rank >= max),
            credited: item.mastery_rank,
            maximum: item.max_rank,
            xp: item.mastery_xp,
            remaining_xp: remaining_xp.get(item.item_type).copied().flatten()
                .or_else(|| {
                    let (rank, maximum, banked) = (item.mastery_rank?, item.max_rank?, item.mastery_xp?);
                    if rank >= maximum { return Some(0); }
                    let per_rank = if rank > 0 {
                        u64::from(banked / u16::from(rank))
                    } else {
                        mastery_xp_per_rank?
                    };
                    Some((u64::from(maximum) - u64::from(rank)) * per_rank)
                }),
            gilding: item.needs_gilding,
            subsumed: subsumed(item.item_type, item_name(item.item_type), category(item.item_type, observed.get(item.item_type).copied())),
            prime, vaulted, mastery_required, parts_owned: parts.get(item.item_type).map(|row| row.collection_owned),
            parts_progress: parts.get(item.item_type).copied(),
            components: card_parts::project(item.item_type, card_stock.as_ref()),
            dojo_research: crate::inventory_sets::dojo_research(item.item_type),
        }}).collect();
        let tracked_ids: BTreeSet<_> = tracked.iter().map(|item| item.item_type).collect();
        let mastery_history_available = source_time(inventory).is_some() && warning.is_none() && has_mastery_history(snapshot);
        if source_time(inventory).is_some() {
            collection.extend(masterable.iter().filter(|id| !tracked_ids.contains(*id)).map(|id| {
                let presentation = crate::item_catalog::presentation(id);
                let status = mastery_equipment_status(id);
                let (maximum, remaining_xp) = untracked_mastery_xp(status, mastery_history_available);
                Equipment {
                    name: mastery_item_name(id).into(), id: (*id).into(), category: category(id, None), owned: None,
                    image: presentation.image, fallback_image: presentation.fallback_image,
                current: None, mastered: false, credited: None, maximum, xp: None, remaining_xp, gilding: false,
                subsumed: subsumed(id, item_name(id), category(id, None)),
                prime: status.prime, vaulted: status.vaulted, mastery_required: status.mastery_required,
                    parts_owned: parts.get(id).map(|row| row.collection_owned), parts_progress: parts.get(id).copied(),
                    components: card_parts::project(id, card_stock.as_ref()),
                    dojo_research: crate::inventory_sets::dojo_research(id),
            }}));
        }
        let completion = completion::project(snapshot, regions);
        let trusted_inventory = source_time(inventory).is_some() && warning.is_none();
        let observed_xp = trusted_inventory.then(|| observed_account_xp(&tracked, &completion)).flatten();
        let mut account = account_progress(snapshot, observed_xp);
        let mut roadmap: Vec<_> = roadmap::recommend(&candidates).easy.into_iter().filter(|item| included(item.item_type)).map(|item| Suggestion {
            id: item.item_type.into(),
            name: mastery_item_name(item.item_type).into(),
            xp: item.remaining_xp,
            action: item.access.map(action_label).unwrap_or("Faire progresser"),
            access: item.access.unwrap_or(roadmap::Access::Owned),
            ready: false,
            blueprint_credits: None,
            foundry_state: None,
        }).collect();
        let foundry_states_available = source_time(inventory).is_some() && warning.is_none() && library.recipes.is_some();
        if let Some(book) = library.recipes.as_ref().filter(|_| foundry_states_available) {
            roadmap.extend(foundry_suggestions(inventory, book, &tracked, &masterable));
        }
        let remaining: BTreeMap<_, _> = collection.iter().map(|item| (item.id.as_str(), item.remaining_xp)).collect();
        order_suggestions(&mut roadmap, &remaining);
        if let Some(account) = account.as_mut().filter(|_| trusted_inventory) {
            let xp = |item: &Suggestion| item.xp.or(remaining.get(item.id.as_str()).copied().flatten()).unwrap_or_default();
            let starting_xp = account.total_xp.or(account.observed_xp).zip(account.rank)
                .and_then(|(xp, rank)| (xp >= roadmap::threshold_xp(rank)).then_some(xp));
            account.banked_rank = projected_mastery_rank(account.rank, starting_xp, 0);
            account.easy_rank = projected_mastery_rank(account.rank, starting_xp, roadmap.iter().map(xp).sum());
            account.ready_rank = projected_mastery_rank(account.rank, starting_xp, roadmap.iter().filter(|item| item.ready).map(xp).sum());
            let objective_xp = objective_ids.iter().collect::<BTreeSet<_>>()
                .into_iter().filter_map(|id| remaining.get(id.as_str()).copied().flatten()).sum();
            account.objective_rank = projected_mastery_rank(account.rank, starting_xp, objective_xp);
        }
        let equipment_detail = detail_id.and_then(|id| {
            let equipment = collection.iter().find(|row| row.id == id)?;
            let stock = (source_time(inventory).is_some() && warning.is_none())
                .then(|| crate::foundry_view::craft_inventory(inventory));
            let recipes = library.recipes.as_ref().map(|book| equipment_recipes(&id, book, stock.as_ref()));
            let sources = acquisitions.as_ref().map(|(catalog, _)| catalog)
                .and_then(|catalog| catalog.by_product.get(&id)).cloned();
            let owned = stock.as_ref().and_then(|(stock, _)| {
                stock.get(&id).copied().or_else(|| (equipment.owned == Some(false)).then_some(0))
            });
            Some(EquipmentDetail {
                id, owned: owned.map(|value| value.to_string()), recipes_loaded: recipes.is_some(),
                recipes: recipes.unwrap_or_default(), sources,
            })
        });
        let acquisitions = acquisitions.map(|(catalog, _)| {
            let excluded = collection.iter()
                .filter(|item| item.owned == Some(true) || item.mastered)
                .map(|item| item.id.as_str())
                .chain(roadmap.iter().map(|item| item.id.as_str())).collect();
            catalog.offers(inventory, &excluded, included)
        });
        let hard: Vec<_> = circuit.iter().map(String::as_str).collect();
        let known_incarnons = incarnon_catalog.unwrap_or(&OFFLINE_INCARNON_CATALOG);
        let incarnons = incarnon::project(snapshot, Some(known_incarnons), &hard).into_iter().map(|item| {
            let (image, fallback_image) = item.adapter_type.iter().chain(item.item_type.iter())
                .map(|id| crate::item_catalog::presentation(id))
                .find(|metadata| metadata.image.is_some() || metadata.fallback_image.is_some())
                .map(|metadata| (metadata.image, metadata.fallback_image)).unwrap_or_default();
            let installed_variants = item.installed_variants.into_iter().map(|id| {
                IncarnonVariant { name: item_name(&id).into(), id }
            }).collect();
            Incarnon {
            name: item.item_type.as_deref().map(item_name).filter(|name| *name != item.item_type.as_deref().unwrap_or_default().rsplit('/').next().unwrap_or_default()).unwrap_or(&item.name).into(),
            id: item.item_type,
            kind: match item.kind {
                incarnon::IncarnonKind::Genesis => "Genesis",
                incarnon::IncarnonKind::Native => "Natif",
                incarnon::IncarnonKind::Unknown => "Type inconnu",
            },
            slot: item.slot.map(|slot| match slot {
                incarnon::IncarnonSlot::Primary => "Principale",
                incarnon::IncarnonSlot::Secondary => "Secondaire",
                incarnon::IncarnonSlot::Melee => "Mêlée",
            }),
            owned: item.ownership_known.then_some(item.weapon_owned),
            blueprint: item.blueprint_owned,
            adapters: item.adapter_count.to_string(),
            unlocked: item.unlocked,
            evolution: item.evolution,
            weeks: item.circuit_weeks,
            image,
            fallback_image,
            installed_variants,
        }}).collect();
        let objective_materials = if source_time(inventory).is_some() && !objective_ids.is_empty() {
            library.recipes.as_ref().map(|book| objective_materials(
                &objective_ids, &collection, inventory, book, load_goal_requirements == Some(true),
            ))
        } else { None };
        let codex = (load_codex == Some(true)).then(|| {
            let local = (warning.is_none() && source_time(inventory).is_some()).then_some(snapshot);
            codex::project(local)
        });
        let codex_detail = codex_detail_id.as_deref().and_then(codex::entry_detail);
        let incomplete_sets = (load_sets == Some(true)).then(|| {
            let mut rows = crate::inventory_sets::incomplete_sets(inventory);
            rows.retain(|row| included(row.id));
            rows
        });
        let archon_shards = upgrades::shard_summary(snapshot);
        let route_targets = || {
            let easy: BTreeSet<_> = roadmap.iter().map(|row| row.id.as_str()).collect();
            collection.iter().filter(|item| !item.mastered && item.owned != Some(true) && !easy.contains(item.id.as_str()))
                .map(|item| (item.id.as_str(), item.remaining_xp)).collect::<BTreeMap<_, _>>()
        };
        let platinum_routes = (trusted_inventory && (load_platinum_routes == Some(true)
            || roadmap_prices.as_ref().is_some_and(|prices| !prices.is_empty())))
            .then(|| platinum_routes(inventory, &route_targets(), library.recipes.as_ref(), roadmap_prices.as_ref()));
        if let Some(prices) = &mut roadmap_prices {
            if let Some(routes) = &platinum_routes {
                let ids: BTreeSet<_> = routes.iter().flat_map(|route| {
                    std::iter::once(route.id).chain(route.parts.iter().map(|part| part.id))
                }).collect();
                prices.retain(|id, _| ids.contains(id.as_str()));
            } else {
                prices.clear();
            }
        }
        let (relic_routes, relic_error) = match library.catalog.as_ref().filter(|_| cached_roadmap || explicit_relics) {
            Some(catalog) if trusted_inventory => {
                (Some(relic_routes::project(inventory, catalog, &route_targets(), library.recipes.as_ref())), None)
            }
            Some(_) => (None, Some("Un inventaire valide est nécessaire pour calculer le stock de reliques.".into())),
            None => (None, fetch_error),
        };
        let source_revision = inventory.revision();
        Ok(Snapshot { source: source_time(inventory), source_revision, warning, collection, mastery_history_available, account, completion, completion_error, incomplete_sets, roadmap, foundry_states_available, incarnons, circuit, catalog_warning, objective_materials, acquisitions, equipment_detail, codex, codex_detail, archon_shards, relic_routes, relic_error, platinum_routes, roadmap_prices, roadmap_price_warning })
    }).await.map_err(|error| error.to_string())?
}
