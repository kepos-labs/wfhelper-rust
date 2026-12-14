#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod activity_log;
mod activity_view;
mod arbitration_replay;
mod personal_loadouts;
mod api_helper_install;
mod arbitration_reminders;
mod catalog_apply;
mod catalog_cache;
mod catalog_signature;
mod equipment_catalog;
mod foundry_view;
mod history_view;
mod inventory_follow;
mod inventory_mod_ranks;
mod inventory_source;
mod inventory_sets;
mod pet_genetics;
mod item_catalog;

#[tauri::command]
async fn localized_item_names(app: tauri::AppHandle, language: String) -> Result<std::collections::BTreeMap<String, String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        catalog_apply::localized_names(&app, &language)
    }).await.map_err(|error| error.to_string())?
}
mod market_view;
mod top_traded;
mod mastery_view;
mod mission_replay;
mod notification_history;
mod profit_taker_replay;
mod overlay_view;
mod reward_capture;
mod relic_picker;
mod reward_live;
mod reward_ocr;
mod reward_signals;
mod riven_view;
mod settings_about;
mod syndicate_recipe_protection;
mod wiki_view;
mod world_view;
mod world_windows;

use serde::Serialize;
use item_catalog::name as item_name;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, UNIX_EPOCH},
};
use wfhelper_rust::{icon_catalog::IconCatalog, relics, Inventory};

const CATALOG: &str = "https://cdn.jsdelivr.net/npm/@wfcd/items@1.1276.6/data/json/Relics.json";
const COMPONENTS: &str =
    "https://cdn.jsdelivr.net/npm/@wfcd/items@1.1276.6/data/json/Components.json";
const BROWSE_EXPORT: &str = "https://browse.wf/warframe-public-export-plus";

#[derive(Default)]
struct Library {
    inventory: Inventory,
    inventory_stats: Option<history_view::inventory::Recorder>,
    inventory_override: Option<PathBuf>,
    inventory_disabled: bool,
    inventory_configured: bool,
    catalog: Option<relics::Catalog>,
    reward_index: Option<wfhelper_rust::reward_match::RewardIndex>,
    public_catalog: catalog_apply::State,
    components: std::collections::BTreeMap<String, (Option<String>, Option<u64>)>,
    recipes: Option<wfhelper_rust::recipes::RecipeBook>,
    relic_icons: Option<RelicIcons>,
}

struct RelicIcons {
    resources: IconCatalog,
    relics: IconCatalog,
    products: std::collections::BTreeMap<String, String>,
}

impl RelicIcons {
    fn load() -> Option<Self> {
        let load = |name| {
            fetch_bytes(&format!("{BROWSE_EXPORT}/{name}.json"), 8 * 1024 * 1024)
                .ok()
                .and_then(|bytes| IconCatalog::parse(&bytes).ok())
        };
        let resources = load("ExportResources");
        let relics = load("ExportRelics");
        if resources.is_none() && relics.is_none() {
            return None;
        }
        let products = fetch_json(&format!("{BROWSE_EXPORT}/ExportRecipes.json"))
            .ok()
            .and_then(|value| {
                Some(
                    value
                        .as_object()?
                        .iter()
                        .filter_map(|(id, recipe)| {
                            Some((id.clone(), recipe["resultType"].as_str()?.to_owned()))
                        })
                        .collect(),
                )
            })
            .unwrap_or_default();
        Some(Self {
            resources: resources.unwrap_or_default(),
            relics: relics.unwrap_or_default(),
            products,
        })
    }

    fn reward_image(&self, id: &str) -> Option<&str> {
        self.resources.get(id).or_else(|| {
            self.products
                .get(id)
                .and_then(|product| self.resources.get(product))
        })
    }
}

#[derive(Serialize)]
struct Reward {
    name: String,
    item_id: Option<String>,
    rarity: Option<String>,
    image: Option<String>,
    fallback_image: Option<String>,
    ducats: Option<u64>,
    chance: f64,
    owned: Option<bool>,
    goal_missing: Option<String>,
    mastery_missing: Option<String>,
}

const FORMA_BLUEPRINT: &str = "/Lotus/Types/Recipes/Components/FormaBlueprint";

fn reward_owned(held: Option<&HashSet<&str>>, id: Option<&str>) -> Option<bool> {
    let held = held?;
    let id = id.filter(|id| id.starts_with("/Lotus/"))?;
    if held.contains(id) {
        return Some(true);
    }
    Some(
        reward_aliases(id)
            .iter()
            .flatten()
            .any(|alias| held.contains(alias.as_str())),
    )
}

fn reward_aliases(id: &str) -> [Option<String>; 2] {
    let weapon_part = id.starts_with("/Lotus/Types/Recipes/Weapons/WeaponParts/");
    if let Some(base) = id.strip_suffix("Blueprint") {
        [
            Some(format!("{base}Component")),
            weapon_part.then(|| base.to_owned()),
        ]
    } else if let Some(base) = id.strip_suffix("Component") {
        [Some(format!("{base}Blueprint")), None]
    } else if weapon_part {
        [Some(format!("{id}Blueprint")), None]
    } else {
        [None, None]
    }
}

fn reward_goal_missing(missing: &wfhelper_rust::recipes::Counts, id: &str) -> Option<String> {
    let count = missing.get(id).copied().or_else(|| {
        reward_aliases(id)
            .iter()
            .flatten()
            .filter_map(|alias| missing.get(alias).copied())
            .max()
    })?;
    Some(count.to_string())
}

#[derive(Serialize)]
struct Variant {
    id: String,
    rewards: Vec<Reward>,
}

#[derive(Serialize)]
struct Relic {
    id: String,
    name: String,
    era: &'static str,
    image: Option<String>,
    counts: [u64; 4],
    other: u64,
    unrefined: Option<Variant>,
    vaulted: Option<bool>,
    variants: [Option<Variant>; 4],
}

#[derive(Serialize)]
struct Snapshot {
    relics: Vec<Relic>,
    source: Option<u64>,
    revision: Option<String>,
    warning: Option<String>,
    goals_warning: Option<String>,
    mastery_warning: Option<String>,
}

#[derive(Serialize)]
struct FittedPart {
    id: String,
    name: String,
}

#[derive(Serialize)]
struct InventoryBuild {
    key: String,
    kind: &'static str,
    parts: Vec<FittedPart>,
}

#[derive(Serialize)]
struct InventoryRow {
    id: String,
    category: String,
    name: String,
    quantity: String,
    image: Option<String>,
    fallback_image: Option<String>,
    protection: Option<inventory_sets::stock_protection::Facts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    build: Option<InventoryBuild>,
}

#[derive(Serialize)]
struct InventorySnapshot {
    marks: std::collections::BTreeMap<String, String>,
    next_claim_ms: Option<i64>,
    rows: Vec<InventoryRow>,
    mod_ranks: Option<inventory_mod_ranks::ByCategory>,
    sets: Vec<inventory_sets::PrimeSet>,
    pet_genetics: Vec<pet_genetics::Animal>,
    archon_shards: Option<mastery_view::ShardSummary>,
    source: Option<u64>,
    revision: Option<String>,
    warning: Option<String>,
}

fn source_time(inventory: &Inventory) -> Option<u64> {
    inventory
        .modified()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|time| time.as_secs())
}

fn refresh_inventory(library: &mut Library) -> Result<bool, String> {
    if library.inventory_disabled {
        return Ok(false);
    }
    let path = library
        .inventory_override
        .clone()
        .or_else(default_inventory_path)
        .ok_or("Chemin de l’inventaire indisponible")?;
    if let Some(new) = Inventory::load(&path, library.inventory.stamp_for(&path))? {
        if let Some(recorder) = &mut library.inventory_stats {
            recorder.accept(&new);
        }
        library.inventory = new;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn default_inventory_path() -> Option<PathBuf> {
    #[cfg(windows)]
    return Some(api_helper_install::preferred_snapshot(&PathBuf::from(
        std::env::var_os("APPDATA")?,
    )));
    #[cfg(not(windows))]
    {
        let roaming = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(roaming.join("WFHelper/api-helper/inventory.json"))
    }
}

fn public_image(name: &str) -> Option<String> {
    if name.len() <= 180
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        && name.ends_with(".png")
    {
        Some(format!(
            "https://cdn.jsdelivr.net/gh/WFCD/warframe-items@master/data/img/{name}"
        ))
    } else {
        None
    }
}

fn fetch_json(url: &str) -> Result<serde_json::Value, String> {
    let bytes = fetch_bytes(url, 12 * 1024 * 1024)?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

fn fetch_bytes(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(22)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    let mut response = ureq::Agent::new_with_config(config)
        .get(url)
        .header(
            "User-Agent",
            concat!("WFHelper-Rust/", env!("CARGO_PKG_VERSION"), " (+https://github.com/kepos-labs/wfhelper-rust)"),
        )
        .call()
        .map_err(|error| error.to_string())?;
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|error| error.to_string())
}

fn refresh(library: &mut Library, force: bool, seen: Option<String>, detail_id: Option<&str>) -> Result<Option<Snapshot>, String> {
    let mut warning = match refresh_inventory(library) {
        Ok(_) => None,
        Err(error) => Some(format!("Inventaire local indisponible · {error}")),
    };
    if library.catalog.is_none() && force {
        match fetch_json(CATALOG).and_then(|value| relics::Catalog::parse(&value)) {
            Ok(catalog) => {
                library.catalog = Some(catalog);
                if let Ok(value) = fetch_json(COMPONENTS) {
                    if let Some(rows) = value.as_array() {
                        library.components = rows
                            .iter()
                            .filter_map(|row| {
                                let id = row["uniqueName"].as_str()?;
                                let image = row["imageName"].as_str().and_then(public_image);
                                Some((id.into(), (image, row["ducats"].as_u64())))
                            })
                            .collect();
                    }
                }
            }
            Err(error) => {
                warning = Some(match warning {
                    Some(previous) => format!("{previous} · Tables WFCD indisponibles · {error}"),
                    None => format!("Tables WFCD indisponibles · {error}"),
                })
            }
        }
    }
    let revision = library.inventory.revision();
    if !force && seen == revision {
        if let Some(warning) = warning {
            return Err(warning);
        }
        return Ok(None);
    }
    if force && library.relic_icons.is_none() && library.catalog.is_some() {
        library.relic_icons = RelicIcons::load();
    }
    let mastery_recipes = if force && library.inventory.modified().is_some() {
        foundry_view::load_mastery_recipes(library)
    } else {
        Ok(())
    };
    let (mastery_missing, mastery_warning) = match mastery_recipes
        .and_then(|_| foundry_view::missing_for_mastery(library))
    {
        Ok(missing) => (missing, None),
        Err(error) => (Default::default(), Some(error)),
    };
    let (missing, goals_warning) = match foundry_view::missing_for_goals(library) {
        Ok(missing) => (missing, None),
        Err(error) => (Default::default(), Some(error)),
    };
    let catalog = library.catalog.as_ref();
    let source = source_time(&library.inventory);
    let held = source.map(|_| {
        library
            .inventory
            .rows
            .iter()
            .filter(|(_, _, amount)| *amount > 0)
            .map(|(_, id, _)| id.as_str())
            .collect::<HashSet<_>>()
    });
    let stock = relics::owned(&library.inventory.rows)
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    // Include the public catalogue in the planner while retaining unrecognised inventory rows.
    let mut rows = library.inventory.rows.clone();
    // A vendor can offer a known relic before WFCD publishes its rewards.
    // This row only identifies the requested group. Counts still come from stock.
    let fallback = detail_id.filter(|id| {
        catalog.and_then(|items| items.get(id)).is_none() && item_catalog::contains(id)
    });
    if let Some(id) = fallback.filter(|id| !stock.contains_key(id)) {
        rows.push(("LevelKeys".into(), id.into(), 1));
    }
    if let Some(catalog) = catalog {
        rows.extend(
            catalog
                .all()
                .filter(|id| !stock.contains_key(id))
                .map(|id| ("LevelKeys".into(), id.into(), 1)),
        );
    }
    let relics = relics::groups(&rows, catalog)
        .into_iter()
        .filter(|group| detail_id.is_none_or(|id| {
            group.variants.iter().flatten().any(|variant| variant == id)
                || group.other.as_ref().is_some_and(|(other, _)| other == id)
        }))
        .map(|group| {
            let id = group
                .variants
                .iter()
                .flatten()
                .next()
                .cloned()
                .or_else(|| group.other.as_ref().map(|(id, _)| id.clone()))
                .unwrap_or_else(|| group.name.clone());
            let vaulted = catalog.and_then(|catalog| group.vaulted(catalog));
            let counts = std::array::from_fn(|i| {
                group.variants[i]
                    .as_deref()
                    .and_then(|id| stock.get(id).copied())
                    .unwrap_or_default()
            });
            let project_variant = |variant: &str| {
                let Some(entry) = catalog.and_then(|catalog| catalog.get(variant)) else {
                    return (fallback == Some(variant))
                        .then(|| Variant { id: variant.to_owned(), rewards: Vec::new() });
                };
                Some(Variant {
                    id: variant.to_owned(),
                    rewards: entry
                        .rewards
                        .iter()
                        .map(|reward| {
                            let component = reward
                                .item_id
                                .as_ref()
                                .and_then(|id| library.components.get(id));
                            let wfcd = reward
                                .image
                                .as_deref()
                                .and_then(public_image)
                                .or_else(|| component.and_then(|(image, _)| image.clone()));
                            let browse = reward
                                .item_id
                                .as_deref()
                                .and_then(|id| library.relic_icons.as_ref()?.reward_image(id))
                                .map(str::to_owned);
                            let (image, fallback_image) = match browse {
                                Some(browse) => (Some(browse), wfcd),
                                None => (wfcd, None),
                            };
                            Reward {
                                name: reward.name.clone(),
                                item_id: reward.item_id.clone(),
                                rarity: reward.rarity.clone(),
                                image,
                                fallback_image,
                                ducats: reward
                                    .ducats
                                    .or_else(|| component.and_then(|(_, ducats)| *ducats))
                                    .or_else(|| {
                                        (reward.item_id.as_deref() == Some(FORMA_BLUEPRINT))
                                            .then_some(0)
                                    }),
                                chance: reward.chance,
                                owned: reward_owned(held.as_ref(), reward.item_id.as_deref()),
                                goal_missing: reward
                                    .item_id
                                    .as_deref()
                                    .and_then(|id| reward_goal_missing(&missing, id)),
                                mastery_missing: reward
                                    .item_id
                                    .as_deref()
                                    .filter(|id| *id != FORMA_BLUEPRINT)
                                    .and_then(|id| reward_goal_missing(&mastery_missing, id)),
                            }
                        })
                        .collect(),
                })
            };
            let variants = group.variants.each_ref().map(|variant| {
                variant.as_deref().and_then(project_variant)
            });
            let unrefined = group.other.as_ref().and_then(|(id, _)| project_variant(id));
            let other = group
                .other
                .as_ref()
                .and_then(|(id, _)| stock.get(id.as_str()).copied())
                .unwrap_or_default();
            Relic {
                image: library
                    .relic_icons
                    .as_ref()
                    .and_then(|icons| {
                        group
                            .variants
                            .iter()
                            .flatten()
                            .find_map(|id| icons.relics.get(id))
                    })
                    .map(str::to_owned)
                    .or_else(|| fallback.and_then(|id| item_catalog::presentation(id).image)),
                id,
                name: fallback.and_then(item_catalog::canonical_name)
                    .map(str::to_owned).unwrap_or(group.name),
                era: group.era,
                counts,
                other,
                unrefined,
                vaulted,
                variants,
            }
        })
        .collect();
    Ok(Some(Snapshot {
        relics,
        source,
        revision,
        warning,
        goals_warning,
        mastery_warning,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_relic_without_rewards_has_a_simple_fiche_and_no_artificial_stock() {
        let id = "/Lotus/Types/Game/Projections/T1VoidProjectionYBronze";
        let mut library = Library { inventory_disabled: true, ..Default::default() };
        let snapshot = refresh(&mut library, false, Some("unseen".into()), Some(id))
            .unwrap().unwrap();
        assert_eq!(snapshot.relics.len(), 1);
        let relic = &snapshot.relics[0];
        assert_eq!(relic.name, "Lith B1 Intact");
        assert_eq!(relic.counts, [0; 4]);
        let variant = relic.variants[0].as_ref().unwrap();
        assert_eq!(variant.id, id);
        assert!(variant.rewards.is_empty());
        assert!(library.inventory.rows.is_empty());
    }

    #[test]
    #[ignore = "requires live Browse.wf public exports"]
    fn public_relic_icons_are_available() {
        for (name, id) in [
            ("ExportResources", "/Lotus/Types/Items/MiscItems/Ferrite"),
            (
                "ExportRelics",
                "/Lotus/Types/Game/Projections/T1VoidProjectionCalibanPrimeEBronze",
            ),
        ] {
            let bytes = fetch_bytes(&format!("{BROWSE_EXPORT}/{name}.json"), 8 * 1024 * 1024)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let catalog = IconCatalog::parse(&bytes)
                .unwrap_or_else(|error| panic!("{name}: {error} ({} bytes)", bytes.len()));
            let icon = catalog.get(id).unwrap_or_else(|| panic!("{name}: missing {id}"));
            let image = fetch_bytes(icon, 2 * 1024 * 1024)
                .unwrap_or_else(|error| panic!("{name}: {icon}: {error}"));
            assert!(
                image.starts_with(b"\x89PNG\r\n\x1a\n"),
                "{name}: {icon} did not return a PNG"
            );
        }
    }

    #[test]
    fn recipe_icons_resolve_through_public_products() {
        let resources = IconCatalog::parse(
            br#"{
            "/Lotus/Direct":{"icon":"/Lotus/Direct.png"},
            "/Lotus/Product":{"icon":"/Lotus/Product.png"}
        }"#,
        )
        .unwrap();
        let icons = RelicIcons {
            resources,
            relics: IconCatalog::default(),
            products: [("/Lotus/Blueprint".into(), "/Lotus/Product".into())].into(),
        };
        assert_eq!(
            icons.reward_image("/Lotus/Direct"),
            Some("https://browse.wf/Lotus/Direct.png")
        );
        assert_eq!(
            icons.reward_image("/Lotus/Blueprint"),
            Some("https://browse.wf/Lotus/Product.png")
        );
        assert_eq!(icons.reward_image("/Lotus/Unknown"), None);
    }

    #[test]
    fn reward_stock_distinguishes_aliases_missing_items_and_unknown_source() {
        let held = HashSet::from([
            "/Lotus/Types/Recipes/Weapons/WeaponParts/TestPartBlueprint",
            "/Lotus/Types/Recipes/WarframeRecipes/TestChassisComponent",
        ]);
        assert_eq!(
            reward_owned(
                Some(&held),
                Some("/Lotus/Types/Recipes/Weapons/WeaponParts/TestPart")
            ),
            Some(true)
        );
        assert_eq!(
            reward_owned(
                Some(&held),
                Some("/Lotus/Types/Recipes/WarframeRecipes/TestChassisBlueprint")
            ),
            Some(true)
        );
        assert_eq!(
            reward_owned(Some(&held), Some(FORMA_BLUEPRINT)),
            Some(false)
        );
        assert_eq!(reward_owned(Some(&held), None), None);
        assert_eq!(reward_owned(None, Some(FORMA_BLUEPRINT)), None);
    }

    #[test]
    fn reward_goal_counts_keep_the_exact_fonderie_requirement() {
        let part = "/Lotus/Types/Recipes/Weapons/WeaponParts/TestPart";
        let blueprint = format!("{part}Blueprint");
        let mut missing = wfhelper_rust::recipes::Counts::from([(blueprint, 3)]);
        assert_eq!(reward_goal_missing(&missing, part), Some("3".into()));
        missing.insert(part.into(), 1);
        assert_eq!(reward_goal_missing(&missing, part), Some("1".into()));
        assert_eq!(reward_goal_missing(&missing, FORMA_BLUEPRINT), None);
    }
}

fn inventory_stacks(inventory: &Inventory) -> impl Iterator<Item = (&str, &str, u64)> {
    let mut built = std::collections::HashMap::new();
    for build in &inventory.modular_builds {
        *built.entry((build.category.as_str(), build.chassis.as_str())).or_insert(0_u64) += 1;
    }
    inventory.rows.iter().filter_map(move |(category, id, quantity)| {
        let built_count = built.get(&(category.as_str(), id.as_str())).copied().unwrap_or(0);
        if built_count > 0 && *quantity <= built_count {
            return None;
        }
        Some((category.as_str(), id.as_str(), quantity - built_count))
    })
}

fn pending_for_display(library: &mut Library, hide_pending: bool) -> std::collections::BTreeMap<String, u64> {
    if !hide_pending {
        return Default::default();
    }
    let mut pending = inventory_sets::pending_blueprints(&library.inventory);
    if !pending.is_empty() {
        let _ = foundry_view::catalog(library);
        pending.retain(|id, _| !world_view::syndicate_reusable_blueprint(library.recipes.as_ref(), id));
    }
    pending
}

fn available_stacks<'a>(
    inventory: &'a Inventory,
    pending: &'a std::collections::BTreeMap<String, u64>,
) -> impl Iterator<Item = (&'a str, &'a str, u64)> {
    inventory_stacks(inventory).filter_map(move |(category, id, quantity)| {
        let reserved = if category == "Recipes" { pending.get(id).copied().unwrap_or(0) } else { 0 };
        let available = quantity.saturating_sub(reserved);
        (available > 0).then_some((category, id, available))
    })
}

fn inventory_display_rows(inventory: &Inventory, pending: &std::collections::BTreeMap<String, u64>) -> Vec<InventoryRow> {
    let protections = inventory_sets::stock_protection::project(inventory.snapshot());
    available_stacks(inventory, pending)
        .map(|(category, id, quantity)| {
            let metadata = item_catalog::presentation(id);
            InventoryRow {
                id: id.to_owned(),
                category: category.to_owned(),
                name: metadata.name.to_owned(),
                quantity: quantity.to_string(),
                image: metadata.image,
                fallback_image: metadata.fallback_image,
                protection: protections.get(&(category, id)).copied(),
                build: None,
            }
        })
        .chain(inventory.modular_builds.iter().map(|build| {
            let base = item_catalog::presentation(&build.chassis);
            let defining = build.defining_part()
                .filter(|id| item_catalog::canonical_name(id).is_some())
                .map(item_catalog::presentation);
            let name = defining.as_ref().map(|entry| entry.name)
                .or_else(|| item_catalog::canonical_name(&build.chassis).map(|_| base.name))
                .unwrap_or(build.kind);
            let (image, fallback_image) = defining.map(|entry| (entry.image, entry.fallback_image))
                .unwrap_or_default();
            InventoryRow {
                id: build.chassis.clone(),
                category: build.category.clone(),
                name: name.to_owned(),
                quantity: "1".into(),
                image: image.or(base.image),
                fallback_image: fallback_image.or(base.fallback_image),
                protection: Some(inventory_sets::stock_protection::Facts::bound()),
                build: Some(InventoryBuild {
                    key: build.key.clone(),
                    kind: build.kind,
                    parts: build.parts.iter().map(|id| FittedPart {
                        id: id.clone(),
                        name: item_catalog::name(id).to_owned(),
                    }).collect(),
                }),
            }
        }))
        .collect()
}

#[cfg(test)]
#[test]
fn inventory_stacks_keep_only_unassembled_modular_copies() {
    let chassis = "/Lotus/Kitgun/Chassis";
    let mut inventory = Inventory::default();
    inventory.rows.push(("Pistols".into(), chassis.into(), 3));
    inventory.rows.push(("LongGuns".into(), chassis.into(), u64::MAX));
    inventory.modular_builds.push(wfhelper_rust::ModularBuild {
        key: "qa-assembled".into(), category: "Pistols".into(), chassis: chassis.into(),
        kind: "Kitgun", parts: Vec::new(),
    });

    assert_eq!(inventory_stacks(&inventory).collect::<Vec<_>>(), [
        ("Pistols", chassis, 2), ("LongGuns", chassis, u64::MAX),
    ]);
    let visible = inventory_display_rows(&inventory, &Default::default());
    assert_eq!(visible.len(), 3);
    assert_eq!(visible.iter().filter(|row| row.build.is_some()).count(), 1);
    assert_eq!(visible[0].quantity, "2");
}

#[cfg(test)]
#[test]
fn pending_recipes_filter_only_reserved_copies_without_changing_stock() {
    let mut inventory = Inventory::default();
    inventory.rows.extend([
        ("Recipes".into(), "/Lotus/A".into(), 3),
        ("Recipes".into(), "/Lotus/B".into(), 1),
        ("MiscItems".into(), "/Lotus/B".into(), 4),
    ]);
    let pending = std::collections::BTreeMap::from([("/Lotus/A".into(), 2), ("/Lotus/B".into(), 2)]);
    let filtered = project_inventory_snapshot(&inventory, None, None, &pending);
    assert_eq!(available_stacks(&inventory, &pending).collect::<Vec<_>>(), [
        ("Recipes", "/Lotus/A", 1), ("MiscItems", "/Lotus/B", 4),
    ]);
    assert_eq!(filtered.rows.iter().map(|r| r.quantity.as_str()).collect::<Vec<_>>(), ["1", "4"]);
    let all = project_inventory_snapshot(&inventory, None, None, &Default::default());
    assert_eq!(all.rows.len(), 3);
    assert_eq!(all.rows[0].quantity, "3");
}

fn project_inventory_snapshot(
    inventory: &Inventory,
    revision: Option<String>,
    warning: Option<String>,
    pending: &std::collections::BTreeMap<String, u64>,
) -> InventorySnapshot {
    let (marks, next_claim_ms) = inventory_sets::inventory_marks(inventory);
    InventorySnapshot {
        marks,
        next_claim_ms,
        rows: inventory_display_rows(inventory, pending),
        mod_ranks: inventory_mod_ranks::project(inventory),
        sets: inventory_sets::prime_sets(inventory, pending),
        pet_genetics: pet_genetics::project(inventory.snapshot()),
        archon_shards: mastery_view::shard_summary(inventory.snapshot()),
        source: source_time(inventory),
        revision,
        warning,
    }
}

#[tauri::command]
async fn inventory_snapshot(
    app: tauri::AppHandle,
    force: bool,
    seen: Option<String>,
    hide_pending: Option<bool>,
) -> Result<Option<InventorySnapshot>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let warning = match refresh_inventory(&mut library) {
            Ok(_) => None,
            Err(error) if !force => return Err(format!("Inventaire local indisponible · {error}")),
            Err(error) => Some(format!("Inventaire local indisponible · {error}")),
        };
        let inventory = &library.inventory;
        let revision = inventory.revision();
        if !force && seen == revision {
            return Ok(None);
        }
        let pending = pending_for_display(&mut library, hide_pending.unwrap_or(true));
        Ok(Some(project_inventory_snapshot(&library.inventory, revision, warning, &pending)))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn relic_snapshot(app: tauri::AppHandle, force: bool, seen: Option<String>) -> Result<Option<Snapshot>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        refresh(&mut library, force, seen, None)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn relic_description(id: String) -> Option<&'static str> {
    item_catalog::description(&id)
}

#[derive(Serialize)]
struct WorldRelicDetail {
    #[serde(flatten)]
    relic: Relic,
    stock_known: bool,
}

#[tauri::command]
async fn world_relic_detail(app: tauri::AppHandle, mut id: String) -> Result<Option<WorldRelicDetail>, String> {
    if id.len() > 500 || id.chars().any(char::is_control) {
        return Err("Identifiant de relique Warframe invalide.".into());
    }
    if !id.starts_with("/Lotus/") {
        let Some(projection) = item_catalog::relic_source_id(&id) else { return Ok(None) };
        id = projection.to_owned();
    }
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let snapshot = refresh(&mut library, true, None, Some(&id))?;
        Ok(snapshot.and_then(|snapshot| {
            let relic = snapshot.relics.into_iter()
                .find(|relic| relic.unrefined.is_some() || relic.variants.iter().any(Option::is_some))?;
            Some(WorldRelicDetail { relic, stock_known: snapshot.source.is_some() })
        }))
    }).await.map_err(|error| error.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                let app = tauri::Manager::app_handle(window).clone();
                tauri::async_runtime::spawn_blocking(move || world_windows::close_world_windows(&app));
            }
            #[cfg(windows)]
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                reward_live::native::stop(window);
            }
            #[cfg(not(windows))]
            let _ = (window, event);
        })
        .manage(Mutex::new(Library::default()))
        .manage(Mutex::new(market_view::CatalogCache::default()))
        .manage(market_view::RewardQuotes::default())
        .manage(Mutex::new(wiki_view::WikiCatalog::default()))
        .setup(|app| {
            use tauri::Manager;
            arbitration_reminders::initialize(app.handle())?;
            #[cfg(windows)]
            app.manage(reward_live::native::Session::default());
            let state = app.state::<Mutex<Library>>();
            let mut library = state.lock().map_err(|error| error.to_string())?;
            library.inventory_stats = app.path().app_config_dir().ok().map(|directory| {
                history_view::inventory::Recorder::new(directory.join("local-inventory-stats.json"))
            });
            inventory_source::initialize(app.handle(), &mut library, std::env::args_os().nth(1).map(PathBuf::from));
            drop(library);
            catalog_apply::start(app.handle().clone());
            inventory_follow::start(app.handle());
            world_windows::restore_on_launch(app.handle().clone());
            Ok(())
        })
        .invoke_handler(world_windows::scope(tauri::generate_handler![
            relic_snapshot,
            inventory_snapshot,
            localized_item_names,
            catalog_apply::catalog_status,
            market_view::inventory_market_values,
            top_traded::top_traded,
            inventory_source::inventory_source,
            api_helper_install::api_helper_install_status,
            api_helper_install::install_api_helper,
            api_helper_install::open_api_helper_folder,
            inventory_source::change_inventory_source,
            inventory_source::set_inventory_disabled,
            inventory_source::pick_inventory_file,
            inventory_source::pick_aleca_inventory_file,
            inventory_source::export_inventory,
            history_view::import_stats,
            history_view::local_inventory_stats,
            history_view::choose_stats_source,
            history_view::poll_stats_source,
            history_view::stop_stats_source,
            history_view::export_history,
            activity_view::import_activity,
            personal_loadouts::personal_loadouts,
            activity_view::choose_activity_source,
            activity_view::poll_activity_source,
            activity_view::stop_activity_source,
            mission_replay::replay_mission_log,
            profit_taker_replay::replay_profit_taker_log,
            profit_taker_replay::archive::saved_profit_taker_replays,
            profit_taker_replay::archive::archive_profit_taker_replay,
            profit_taker_replay::archive::discard_profit_taker_replay,
            arbitration_replay::replay_arbitration_log,
            arbitration_replay::archive::saved_arbitration_replays,
            arbitration_replay::archive::archive_arbitration_replay,
            arbitration_replay::archive::discard_arbitration_replay,
            mission_replay::observed_missions,
            mission_replay::archive_mission_log,
            mission_replay::follow::choose_mission_log,
            mission_replay::follow::poll_mission_log,
            mission_replay::follow::stop_mission_log,
            history_view::import_trades,
            history_view::trade_ledger_snapshot,
            history_view::trade_ledger_preview,
            history_view::trade_ledger_import,
            history_view::trade_ledger_update,
            history_view::trade_ledger_export,
            foundry_view::foundry_snapshot,
            foundry_view::load_foundry_catalog,
            foundry_view::import_recipes,
            foundry_view::change_goal,
            foundry_view::recipe_plan,
            foundry_view::item_recipe_tree,
            mastery_view::mastery_snapshot,
            mastery_view::world_item_detail,
            mastery_view::codex::choose_codex_profile,
            mastery_view::codex::refresh_online_codex,
            mastery_view::codex::current_online_codex,
            mastery_view::codex::set_preferred_codex_profile,
            mastery_view::codex::link_online_codex_to_inventory,
            mastery_view::codex::forget_online_codex,
            mastery_view::codex::poll_codex_profile,
            mastery_view::codex::stop_codex_profile,
            market_view::market_search,
            market_view::market_offers,
            market_view::market_closed_average,
            market_view::world_market_price,
            market_view::market_closed_history,
            market_view::market_open_item,
            market_view::market_item_set,
            market_view::relic_quotes,
            riven_view::riven_snapshot,
            settings_about::about_open_link,
            settings_about::about_open_release,
            settings_about::about_versions,
            settings_about::about_check_update,
            riven_view::riven_market_offers,
            riven_view::riven_finder_catalog,
            wiki_view::wiki_search,
            wiki_view::wiki_open_page,
            overlay_view::overlay_preview,
            overlay_view::overlay_layout,
            overlay_view::save_overlay_layout,
            overlay_view::overlay_relic_preview,
            overlay_view::overlay_riven_preview,
            overlay_view::overlay_relic_shortcut,
            reward_capture::scan_reward_image,
            reward_capture::quote_reward_capture,
            reward_capture::reward_capture_preview,
            reward_live::reward_live_active,
            reward_live::reward_diagnostics,
            reward_live::set_reward_scale,
            reward_live::open_reward_folder,
            reward_ocr::reward_ocr_priority,
            reward_live::reward_live_status,
            reward_live::set_reward_live,
            reward_live::set_relic_picker_players,
            reward_live::set_relic_picker_filters,
            reward_live::preview_live_relic_picker,
            world_view::world_snapshot,
            world_view::fissure_notifications::configure_world_alerts,
            world_windows::open_world_window,
            world_windows::world_window_pin,
            world_windows::world_open_link,
            world_windows::world_workspaces,
            world_view::tracking::world_tracker_evidence,
            world_view::nightwave_offerings,
            world_view::vendors::adversary::adversary_vendor_snapshot,
            world_view::nightwave::nightwave_tracker,
            world_view::arbitration_schedule,
            notification_history::notification_history,
            arbitration_reminders::arbitration_reminders,
            world_view::baro_catalog,
            relic_description,
            world_relic_detail,
            world_view::syndicate_snapshot
        ]))
        .run(tauri::generate_context!())
        .expect("démarrage de WFHelper Rust");
}
