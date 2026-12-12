use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{LazyLock, Mutex},
};
use tauri::Manager;
use wfhelper_rust::drops::{self, DropKind, DropRow, DropTable, SearchMode};

#[path = "wiki_codex.rs"]
mod codex;

#[path = "wiki_cache.rs"]
mod cache;
pub(crate) use cache::WikiCatalog;
const PAGE_SIZE: usize = 60;
const VEILBREAKER_SOURCE: &str = "https://www.warframe.com/en/patch-notes/pc/35-0-0";
static ITEM_NAMES: LazyLock<Vec<ItemAlias<'static>>> = LazyLock::new(|| {
    let mut aliases: Vec<_> = include_str!("wiki_items.tsv")
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some(ItemAlias {
                name: fields.next()?,
                id: fields.next()?,
                parent: fields.next().filter(|value| !value.is_empty()),
            })
        })
        .collect();
    // Include missing blueprint aliases from the same product join as the UI.
    // Keep established aliases and leave collisions to exact_alias.
    let known: HashSet<_> = aliases.iter().map(|alias| alias.id).collect();
    for (id, name) in BLUEPRINT_NAMES.iter() {
        if !known.contains(id) {
            aliases.push(ItemAlias { name, id, parent: None });
        }
    }
    aliases.sort_unstable_by_key(|alias| alias.name);
    aliases
});

static BLUEPRINT_NAMES: LazyLock<Vec<(&'static str, String)>> = LazyLock::new(|| {
    let labels = crate::item_catalog::ItemNames::new("en").display_names();
    include_str!("item_catalog/blueprint-products.tsv").lines().filter_map(|line| {
        let (id, _) = line.split_once('\t')?;
        let name = labels.get(id)?.trim().to_lowercase();
        name.ends_with(" blueprint").then_some((id, name))
    }).collect()
});

static NAMES_BY_ID: LazyLock<BTreeMap<&'static str, Vec<&'static str>>> = LazyLock::new(|| {
    let mut names = BTreeMap::<_, Vec<_>>::new();
    for alias in ITEM_NAMES.iter() {
        if exact_alias(alias.name, &ITEM_NAMES).is_some_and(|(id, _)| id == alias.id) {
            names.entry(alias.id).or_default().push(alias.name);
        }
    }
    names
});

struct ItemAlias<'a> {
    name: &'a str,
    id: &'a str,
    parent: Option<&'a str>,
}

#[derive(Serialize)]
struct ItemTarget<'a> {
    id: &'a str,
    name: &'a str,
}

fn sacrifice_parent(id: &str) -> Option<ItemTarget<'static>> {
    // Pinned PEP blueprint result and WFCD component membership must lead to
    // one exact item identity. Localized display names never participate.
    let parent = include_str!("syndicate_wiki_parents.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find_map(|(component, parent)| (component == id).then_some(parent))?;
    Some(ItemTarget {
        id: parent,
        name: crate::item_catalog::name(parent),
    })
}

#[derive(Serialize)]
struct ItemLinks<'a> {
    inventory: Option<ItemTarget<'a>>,
    mastery: Option<ItemTarget<'a>>,
}

fn exact_alias<'a>(query: &str, index: &[ItemAlias<'a>]) -> Option<(&'a str, Option<&'a str>)> {
    let name = drops::item_base(query.trim()).to_lowercase();
    let range = index.partition_point(|entry| entry.name < name.as_str())
        ..index.partition_point(|entry| entry.name <= name.as_str());
    let mut matching = index[range].iter();
    let first = matching.next()?;
    let mut parent = first.parent;
    for next in matching {
        if first.id != next.id {
            return None;
        }
        if next.parent != first.parent {
            parent = None;
        }
    }
    Some((first.id, parent))
}

pub(crate) fn exact_item_id(query: &str) -> Option<&'static str> {
    exact_alias(query, &ITEM_NAMES).map(|(id, _)| id)
}

fn item_links(app: &tauri::AppHandle, query: &str) -> Option<ItemLinks<'static>> {
    let (id, parent) = exact_alias(query, &ITEM_NAMES)?;
    let state = app.state::<Mutex<crate::Library>>();
    let mut library = state.lock().ok()?;
    crate::refresh_inventory(&mut library).ok()?;
    crate::source_time(&library.inventory)?;
    let target = |id| ItemTarget {
        id,
        name: crate::item_catalog::name(id),
    };
    let inventory = library
        .inventory
        .rows
        .iter()
        .any(|(_, row_id, count)| row_id == id && *count > 0)
        .then(|| target(id));
    let mastery_id = parent.unwrap_or(id);
    let mastery = crate::equipment_catalog::ids()
        .any(|row| row == mastery_id)
        .then(|| target(mastery_id));
    (inventory.is_some() || mastery.is_some()).then_some(ItemLinks { inventory, mastery })
}

type RelicTables = BTreeMap<String, BTreeMap<Refinement, Vec<RelicReward>>>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
enum Refinement {
    Intact,
    Exceptional,
    Flawless,
    Radiant,
}

#[derive(Serialize)]
struct RelicReward {
    item: String,
    chance: f64,
}

fn relic_tables(value: &serde_json::Value) -> RelicTables {
    let mut result = RelicTables::new();
    for row in value["relics"].as_array().into_iter().flatten() {
        let (Some(tier), Some(name)) = (row["tier"].as_str(), row["relicName"].as_str()) else {
            continue;
        };
        let state = match row["state"].as_str() {
            Some("Intact") => Refinement::Intact,
            Some("Exceptional") => Refinement::Exceptional,
            Some("Flawless") => Refinement::Flawless,
            Some("Radiant") => Refinement::Radiant,
            _ => continue,
        };
        let Some(rewards) = row["rewards"].as_array() else {
            continue;
        };
        let rewards: Vec<_> = rewards
            .iter()
            .filter_map(|row| {
                let item = row["itemName"].as_str()?.trim();
                let chance = row["chance"].as_f64()?;
                (!item.is_empty() && (0.0..=100.0).contains(&chance)).then(|| RelicReward {
                    item: item.into(),
                    chance,
                })
            })
            .collect();
        if !rewards.is_empty() {
            result
                .entry(format!("{tier} {name} Relic").to_lowercase())
                .or_default()
                .insert(state, rewards);
        }
    }
    result
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    Item,
    Place,
    Enemy,
    Spawn,
    Parent,
}

#[derive(Serialize)]
struct Row<'a> {
    item: &'a str,
    item_query: &'a str,
    place: &'a str,
    place_query: &'a str,
    place_mode: &'static str,
    chance: Option<f64>,
    rarity: Option<&'a str>,
    standing: Option<u64>,
    kind: &'static str,
    mode: Option<&'a str>,
    has_acquisition_source: bool,
    item_is_relic: bool,
}

#[derive(Serialize)]
struct Page<'a> {
    blueprint_source: bool,
    stale: bool,
    checked_at: Option<u64>,
    rows: Vec<Row<'a>>,
    total: usize,
    page: usize,
    pages: usize,
    enemy: Option<&'a codex::Enemy>,
    spawn_nodes: Vec<&'a codex::SpawnNode>,
    relic: Option<&'a BTreeMap<Refinement, Vec<RelicReward>>>,
    has_relic_sources: bool,
    item_links: Option<ItemLinks<'a>>,
}

fn row_detail<'a>(row: &'a DropRow, relics: &RelicTables) -> Row<'a> {
    let item_query = drops::item_base(&row.item);
    let place_query = drops::base_location(row);
    Row {
        item: &row.item,
        item_query,
        place: &row.place,
        place_query,
        place_mode: if row.kind == DropKind::Enemy {
            "enemy"
        } else {
            "place"
        },
        chance: row.chance,
        rarity: row.rarity.as_deref(),
        standing: row.standing,
        kind: match row.kind {
            DropKind::Enemy => "Ennemi",
            DropKind::Mission => "Mission",
            DropKind::Relic => "Relique",
            DropKind::Bounty => "Mise à prix",
            DropKind::Sortie => "Sortie",
            DropKind::Quest => "Quête",
            DropKind::Syndicate => "Syndicat",
            DropKind::Dojo => "Dojo",
        },
        mode: row.game_mode.as_deref(),
        has_acquisition_source: acquisition_source(&row.item, &row.place, row.kind).is_some(),
        item_is_relic: relics.contains_key(&item_query.to_lowercase()),
    }
}

fn prioritize_owned_relic_sources(rows: &mut [&DropRow], owned: &[String]) {
    if owned.is_empty() {
        return;
    }
    let names = owned.iter().map(String::as_str).collect::<HashSet<_>>();
    // Keep both the owned group and the rest in the original drop-table order.
    rows.sort_by_cached_key(|row| {
        row.kind != DropKind::Relic || !names.contains(drops::base_location(row).to_ascii_lowercase().as_str())
    });
}

fn source_query<'a>(table: &DropTable, display_name: &'a str, id: &str) -> &'a str {
    let has_sources = |name| table.detail(name, SearchMode::Item).total != 0;
    if exact_alias(display_name, &ITEM_NAMES).is_some_and(|(known, _)| known == id)
        && has_sources(display_name)
    {
        return display_name;
    }

    NAMES_BY_ID
        .get(id)
        .into_iter()
        .flatten()
        .copied()
        .find(|name| has_sources(name))
        .unwrap_or_default()
}

// Match EnemyDetailModal before pagination so variants cannot displace the named enemy.
fn order_codex_drops(rows: &mut [&DropRow], query: &str) {
    let name = query.trim();
    rows.sort_by(|a, b| {
        let exact = |row: &DropRow| row.place.trim().eq_ignore_ascii_case(name);
        exact(b).cmp(&exact(a))
            .then_with(|| b.chance.unwrap_or_default().total_cmp(&a.chance.unwrap_or_default()))
    });
}

#[tauri::command]
pub(crate) async fn wiki_search(
    app: tauri::AppHandle,
    query: String,
    mode: Mode,
    page: usize,
    reload: bool,
    exact: Option<bool>,
    item_id: Option<String>,
    owned_relic_sources: Option<Vec<String>>,
    codex_order: Option<bool>,
    component: Option<bool>,
) -> Result<serde_json::Value, String> {
    // This relation is bundled metadata. Return it before taking the drop
    // catalogue lock or fetching the public tables.
    let mode = match mode {
        Mode::Spawn => return Ok(codex::spawn_panel(&query)),
        Mode::Parent => {
            return Ok(serde_json::json!({
                "item_parent": item_id.as_deref().and_then(sacrifice_parent),
            }));
        }
        Mode::Item => SearchMode::Item,
        Mode::Place => SearchMode::Place,
        Mode::Enemy => SearchMode::Enemy,
    };
    if query.trim().is_empty() || query.len() > 480 {
        return Err("Indique un objet, un lieu ou un ennemi à rechercher.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<WikiCatalog>>();
        let mut state = state.lock().map_err(|error| error.to_string())?;
        let directory = app.path().app_cache_dir().ok();
        let cached = state.get(directory.as_deref(), reload)?;
        let (table, relics) = (&cached.table, &cached.relics);
        let mut query = if mode == SearchMode::Item && exact == Some(true) {
            item_id
                .as_deref()
                .map_or(query.as_str(), |id| source_query(table, &query, id))
        } else {
            query.as_str()
        };
        let mut blueprint_source = false;
        if component == Some(true) && mode == SearchMode::Item && exact == Some(true) && query.is_empty() {
            if let Some(id) = item_id.as_deref() {
                let library = app.state::<Mutex<crate::Library>>();
                let library = library.lock().map_err(|error| error.to_string())?;
                let keys = crate::item_catalog::component_blueprints(id, library.recipes.as_ref());
                if let [key] = keys.as_slice() {
                    query = source_query(table, "", key);
                    blueprint_source = !query.is_empty();
                }
            }
        }
        let mut result = if exact.unwrap_or(false) {
            table.detail(query, mode)
        } else {
            table.search(query, mode, usize::MAX)
        };
        if mode == SearchMode::Item && exact == Some(true) {
            if let Some(owned) = owned_relic_sources.as_deref() {
                prioritize_owned_relic_sources(&mut result.rows, owned);
            }
        }
        if mode == SearchMode::Place && codex_order == Some(true) {
            order_codex_drops(&mut result.rows, query);
        }
        let enemy = (mode == SearchMode::Enemy)
            .then(|| codex::enemy(query))
            .flatten();
        let relic = (mode == SearchMode::Place && exact == Some(true))
            .then(|| relics.get(&query.trim().to_lowercase()))
            .flatten();
        let has_relic_sources =
            relic.is_some() && table.detail(query, SearchMode::Item).total != 0;
        let pages = result.total.div_ceil(PAGE_SIZE);
        let page = page.min(pages.saturating_sub(1));
        let rows = result
            .rows
            .into_iter()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .map(|row| row_detail(row, relics))
            .collect();
        serde_json::to_value(Page {
            blueprint_source,
            stale: cached.stale,
            checked_at: cached.checked_at,
            rows,
            total: result.total,
            page,
            pages,
            enemy,
            spawn_nodes: codex::spawn_nodes(query, mode),
            relic,
            has_relic_sources,
            item_links: if mode == SearchMode::Item && exact == Some(true) {
                item_links(&app, query)
            } else {
                None
            },
        })
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn wiki_open_page(
    page: String,
    acquisition: Option<String>,
    relic: Option<bool>,
    item_id: Option<String>,
) -> Result<(), String> {
    let url = wiki_destination(&page, acquisition.as_deref(), relic == Some(true), item_id.as_deref())?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        let mut command = {
            let mut command = std::process::Command::new("rundll32.exe");
            command.arg("url.dll,FileProtocolHandler");
            command
        };
        #[cfg(target_os = "macos")]
        let mut command = std::process::Command::new("open");
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let mut command = std::process::Command::new("xdg-open");

        command
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

fn acquisition_source(item: &str, place: &str, kind: DropKind) -> Option<&'static str> {
    (kind == DropKind::Quest
        && item == "Helminth Archon Shard Segment Blueprint"
        && place == "Veilbreaker")
        .then_some(VEILBREAKER_SOURCE)
}

fn wiki_url(title: &str) -> String {
    encoded_url("https://wiki.warframe.com/w/Special:Search?search=", title)
}

fn wiki_destination(
    page: &str,
    acquisition: Option<&str>,
    relic: bool,
    item_id: Option<&str>,
) -> Result<String, String> {
    let title = page.trim();
    if title.is_empty() || title.len() > 480 || title.chars().any(char::is_control) {
        return Err("Indique un titre de page valide.".into());
    }
    if let Some(place) = acquisition {
        return acquisition_source(title, place, DropKind::Quest)
            .map(str::to_owned)
            .ok_or_else(|| "Aucune source officielle associée à cette récompense.".into());
    }
    if relic {
        return Ok(relic_url(title).unwrap_or_else(|| wiki_url(title)));
    }
    let Some(id) = item_id else { return Ok(wiki_url(title)); };
    if !id.starts_with("/Lotus/") || id.len() > 768 || id.chars().any(char::is_control) {
        return Err("Identifiant d’objet invalide.".into());
    }
    let canonical = wfhelper_rust::syndicates::sacrifice_name(id).or_else(|| {
        let [name] = NAMES_BY_ID.get(id)?.as_slice() else { return None };
        // The lookup index uses lowercase aliases. Keep the display spelling
        // when it is already the same canonical title.
        Some(if name.eq_ignore_ascii_case(title) { title } else { *name })
    });
    // MediaWiki's automatic title match redirects to the article when available
    // and falls back to search for catalog labels without a dedicated page.
    Ok(wiki_url(canonical.unwrap_or(title)))
}

fn relic_url(title: &str) -> Option<String> {
    let mut parts = title.split_whitespace();
    let era = parts.next()?;
    let code = parts.next()?;
    if !matches!(era, "Lith" | "Meso" | "Neo" | "Axi" | "Requiem" | "Omnia")
        || code.is_empty()
        || !code.bytes().all(|c| c.is_ascii_alphanumeric())
        || parts.next() != Some("Relic")
        || parts.next().is_some()
    {
        return None;
    }
    Some(encoded_url(
        "https://wiki.warframe.com/w/",
        &format!("{era}_{code}"),
    ))
}

fn encoded_url(base: &str, title: &str) -> String {
    use std::fmt::Write;
    let mut link = base.to_owned();
    for byte in title.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            link.push(char::from(byte));
        } else {
            write!(&mut link, "%{byte:02X}").expect("écriture en mémoire");
        }
    }
    link
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sacrifice_parent_follows_the_exact_blueprint_or_component_id() {
        let links = [
            ("InfTransformClawsWeaponBlade", "InfTransformClaw/InfTransformClawsWeapon"),
            ("InfUziWeaponBarrel", "Infested/Pistols/InfUzi/InfUziWeapon"),
        ];
        let prefix = "/Lotus/Types/Recipes/Weapons/WeaponParts/";
        for (part, expected_suffix) in links {
            let component_id = format!("{prefix}{part}");
            let blueprint_id = format!("{component_id}Blueprint");
            let direct = sacrifice_parent(&component_id).unwrap();
            let blueprint = sacrifice_parent(&blueprint_id).unwrap();
            assert_eq!(direct.id, blueprint.id);
            assert!(direct.id.ends_with(expected_suffix), "{}", direct.id);
        }
        assert!(sacrifice_parent("/Lotus/Unknown/InfTransformClawsWeaponBlade").is_none());
        assert!(sacrifice_parent("Keratinos Blades Blueprint").is_none());
    }

    #[test]
    fn sacrifice_wiki_resolves_the_exact_id_and_keeps_legacy_routes() {
        let catalyst = "/Lotus/Types/Items/MiscItems/OrokinCatalyst";
        let blades = "/Lotus/Types/Recipes/Weapons/WeaponParts/InfTransformClawsWeaponBladeBlueprint";
        let gallium = "/Lotus/Types/Items/MiscItems/Gallium";
        assert_eq!(exact_item_id("Forma"), None);
        assert_eq!(
            wiki_destination("Ancien libellé", None, false, Some("/Lotus/Types/Items/MiscItems/Forma")),
            Ok(wiki_url("Forma")),
        );
        assert_eq!(
            wiki_destination("Catalyseur Orokin", None, false, Some(catalyst)),
            Ok(wiki_url("Orokin Catalyst")),
        );
        assert_eq!(
            wiki_destination("Schéma · Keratinos - Lames", None, false, Some(blades)),
            Ok(wiki_url("Keratinos Blades Blueprint")),
        );
        let parent = sacrifice_parent(blades).unwrap();
        assert_eq!(
            wiki_destination(parent.name, None, false, Some(parent.id)),
            Ok(wiki_url("Keratinos")),
        );
        assert_eq!(
            wiki_destination("Catalyseur Orokin", None, false, Some(gallium)),
            Ok(wiki_url("Gallium")),
        );
        let decoration = "/Lotus/Types/Items/ShipDecos/ResourceDecoItemGallium";
        assert_eq!(
            wiki_destination("Décoration Gallium", None, false, Some(decoration)),
            Ok(wiki_url("gallium decoration")),
        );
        assert_eq!(
            wiki_destination("Catalyseur Orokin", None, false, Some("/Lotus/Unknown")),
            Ok(wiki_url("Catalyseur Orokin")),
        );
        assert!(wiki_destination("Catalyseur Orokin", None, false, Some("https://example.org")).is_err());
        assert_eq!(
            wiki_destination("Catalyseur Orokin", None, false, None),
            Ok(wiki_url("Catalyseur Orokin")),
        );
        assert_eq!(
            wiki_destination("Lith A1 Relic", None, true, Some(catalyst)),
            Ok(relic_url("Lith A1 Relic").unwrap()),
        );
        assert_eq!(
            wiki_destination("Helminth Archon Shard Segment Blueprint", Some("Veilbreaker"), false, Some(catalyst)),
            Ok(VEILBREAKER_SOURCE.into()),
        );
    }

    #[test]
    fn codex_orders_exact_enemy_drops_ahead_of_more_common_variants() {
        let table = drops::parse(&json!({"enemyModTables":[
            {"enemyName":"Butcher Eximus","mods":[{"modName":"Gamma","chance":33}]},
            {"enemyName":"Butcher","mods":[{"modName":"Beta","chance":0.2},{"modName":"Alpha","chance":2.5}]}
        ]})).unwrap();
        let mut rows = table.search("butcher", SearchMode::Place, usize::MAX).rows;
        order_codex_drops(&mut rows, "butcher");
        assert_eq!(rows.iter().map(|row| row.item.as_str()).collect::<Vec<_>>(), ["Alpha", "Beta", "Gamma"]);
    }

    #[test]
    fn syndicate_preview_prioritizes_relations_from_later_pages_without_reordering_peers() {
        let names = ["A1", "C1", "Z9"];
        let relics = names.map(|name| json!({
            "tier": "Lith", "relicName": name, "state": "Intact",
            "rewards": [{"itemName": "Forma Blueprint", "chance": 2}]
        }));
        let missions: BTreeMap<_, _> = (0..PAGE_SIZE).map(|i| (
            format!("Node {i:02}"),
            json!({"gameMode": "Survival", "rewards":[{"itemName":"Forma Blueprint", "chance":50}]}),
        )).collect();
        let table = drops::parse(&json!({"relics": relics, "missionRewards": {"Earth": missions}})).unwrap();
        let original = table.detail("Forma Blueprint", SearchMode::Item).rows;
        assert!(original.len() > PAGE_SIZE);
        assert!(!original[..PAGE_SIZE].iter().any(|row| row.place == "Lith Z9 Relic"));
        let mut ordered = original.clone();
        prioritize_owned_relic_sources(&mut ordered, &["lith z9 relic".into(), "lith c1 relic".into()]);
        assert_eq!((ordered[0].place.as_str(), ordered[1].place.as_str()), ("Lith C1 Relic", "Lith Z9 Relic"));
        assert_eq!(ordered[2].place, original[0].place);
        assert_eq!(ordered.last().unwrap().place, "Lith A1 Relic");
    }

    #[test]
    fn foundry_weapon_part_resolves_to_its_syndicate_offering() {
        let table = drops::parse(&json!({
            "syndicates": {
                "Steel Meridian": [{"item": "Agkuza Guard", "place": "Steel Meridian, Defender", "standing": 20000, "chance": 100, "rarity": "Common"}],
                "New Loka": [{"item": "Agkuza Blade", "place": "New Loka, Benevolent"}]
            }
        })).unwrap();
        let guard = "/Lotus/Types/Recipes/Weapons/WeaponParts/ArchHookSwordGuard";
        let query = source_query(&table, "Agkuza - Garde", guard);
        let result = table.detail(query, SearchMode::Item);
        assert_eq!(result.total, 1);
        assert_eq!(result.rows[0].place, "Steel Meridian, Defender");
        let payload = serde_json::to_value(row_detail(result.rows[0], &RelicTables::new())).unwrap();
        assert!(payload["chance"].is_null());
        assert!(payload["rarity"].is_null());
        assert_eq!(payload.get("standing"), Some(&json!(20000)));
        let blade = table.detail("Agkuza Blade", SearchMode::Item);
        let payload = serde_json::to_value(row_detail(blade.rows[0], &RelicTables::new())).unwrap();
        assert_eq!(payload.get("standing"), Some(&serde_json::Value::Null));
    }

    #[test]
    fn component_blueprints_find_dojo_research_even_with_a_generic_label() {
        let mut table = DropTable::default();
        drops::add_bundled_sources(&mut table).unwrap();
        for (part, english) in [("Chassis", "chassis"), ("Helmet", "neuroptics"), ("Systems", "systems")] {
            let id = format!("/Lotus/Types/Recipes/WarframeRecipes/Yareli{part}Blueprint");
            let query = source_query(&table, "Schéma", &id);
            assert_eq!(query, format!("yareli {english} blueprint"));
            assert_eq!(table.detail(query, SearchMode::Item).rows[0].place, "Ventkids' Bash Lab");
            assert_eq!(wiki_destination("Blueprint", None, false, Some(&id)), Ok(wiki_url(query)));
        }
    }

    #[test]
    fn source_queries_use_the_inventory_id_over_a_localized_or_misleading_name() {
        let mut table = DropTable::default();
        drops::add_bundled_sources(&mut table).unwrap();
        let blueprint = "/Lotus/Types/Items/ShipFeatureItems/InfestedFoundryArchonShardBlueprint";
        let source = source_query(&table, "Segment d’éclat d’Archonte Helminth", blueprint);
        assert_eq!(source, "helminth archon shard segment blueprint");
        assert_eq!(table.detail(source, SearchMode::Item).rows[0].place, "Veilbreaker");
        assert_eq!(
            source_query(&table, source, "/Lotus/Types/Items/ShipFeatureItems/InfestedFoundryArchonShardFeatureItem"),
            ""
        );
    }

    #[test]
    fn exact_links_reject_homonyms_and_map_a_blueprint_to_its_own_mastery_item() {
        let index = [
            ItemAlias {
                name: "relic",
                id: "/One",
                parent: None,
            },
            ItemAlias {
                name: "relic",
                id: "/Two",
                parent: None,
            },
        ];
        assert!(exact_alias("Relic", &index).is_none());
        assert_eq!(
            exact_alias("2X Orokin Cell", &ITEM_NAMES),
            Some(("/Lotus/Types/Items/MiscItems/OrokinCell", None))
        );
        assert_eq!(
            exact_alias("Nikana Prime Blueprint", &ITEM_NAMES),
            Some((
                "/Lotus/Types/Recipes/Weapons/PrimeNikanaBlueprint",
                Some("/Lotus/Weapons/Tenno/Melee/Swords/PrimeKatana/PrimeNikana")
            ))
        );
        assert!(exact_alias("Nikana Pri", &ITEM_NAMES).is_none());
    }

    #[test]
    fn relic_breakdown_keeps_explicit_refinement_chances_and_uses_a_direct_title() {
        let tables = relic_tables(&json!({"relics":[
            {"tier":"Lith","relicName":"A1","state":"Intact","rewards":[{"itemName":"Rare reward","chance":2}]},
            {"tier":"Lith","relicName":"A1","state":"Radiant","rewards":[{"itemName":"Rare reward","chance":10}]},
            {"tier":"Axi","relicName":"A1","state":"Radiant","rewards":[{"itemName":"Other reward","chance":10}]},
            {"tier":"Lith","relicName":"A1","state":"Exceptional","rewards":[{"itemName":"Bad reward","chance":101}]}
        ]}));
        let lith = &tables["lith a1 relic"];
        assert_eq!(lith[&Refinement::Intact][0].chance, 2.0);
        assert_eq!(lith[&Refinement::Radiant][0].chance, 10.0);
        assert_eq!(lith.len(), 2);
        assert_eq!(
            relic_url("Lith A1 Relic").as_deref(),
            Some("https://wiki.warframe.com/w/Lith_A1")
        );
        assert!(relic_url("Lith A1/../../Other Relic").is_none());
    }

    #[test]
    fn only_the_verified_quest_reward_has_a_patch_note_link() {
        let item = "Helminth Archon Shard Segment Blueprint";
        assert_eq!(
            acquisition_source(item, "Veilbreaker", DropKind::Quest),
            Some(VEILBREAKER_SOURCE)
        );
        assert_eq!(
            acquisition_source(item, "https://elsewhere.test/", DropKind::Quest),
            None
        );
        assert_eq!(
            acquisition_source(item, "Veilbreaker", DropKind::Enemy),
            None
        );
    }

    #[test]
    fn wiki_links_only_pass_the_page_name_under_the_fixed_https_host() {
        assert_eq!(
            wiki_url("Élite & #A"),
            "https://wiki.warframe.com/w/Special:Search?search=%C3%89lite%20%26%20%23A"
        );
        assert!(wiki_url("https://elsewhere.test/").ends_with("https%3A%2F%2Felsewhere.test%2F"));
    }
}
