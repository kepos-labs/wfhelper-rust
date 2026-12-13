use crate::{fetch_json, item_name, refresh_inventory, Library, CATALOG, COMPONENTS};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::Manager;
use wfhelper_rust::{
    relics::Catalog,
    reward_match::{RewardIndex, RewardItem},
};

#[derive(Deserialize, Serialize)]
pub(crate) struct Slot {
    item_id: Option<String>,
    text: Option<String>,
    name: Option<String>,
    ducats: Option<u64>,
    platinum: Option<f64>,
    owned: Option<bool>,
    part_progress: Option<[u64; 2]>,
    set_progress: Option<[u64; 2]>,
}

#[tauri::command]
pub(crate) async fn quote_reward_capture(
    app: tauri::AppHandle,
    mut slots: Vec<Slot>,
) -> Result<Vec<Slot>, String> {
    if !(1..=4).contains(&slots.len()) {
        return Err("Indique entre une et quatre récompenses.".into());
    }
    let ids = slots
        .iter()
        .filter_map(|slot| slot.item_id.clone())
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Ok(slots);
    }
    let result = crate::market_view::relic_quotes(app, ids).await?;
    for slot in &mut slots {
        if let Some(id) = &slot.item_id {
            if let Some(price) = result.prices.get(id) {
                slot.platinum = price.filter(|price| *price > 0.0);
            }
            if slot.ducats.is_none() {
                slot.ducats = result.ducats.get(id).copied().map(u64::from);
            }
        }
    }
    if let Some(warning) = result.warning {
        if result.prices.is_empty() {
            return Err(warning);
        }
    }
    Ok(slots)
}

#[cfg(windows)]
impl Slot {
    pub(crate) fn identified(&self) -> bool {
        self.name.is_some()
    }

    pub(crate) fn recognized_name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

#[cfg(test)]
pub(super) fn resolve_slot<'a>(index: &'a RewardIndex, candidates: &[String]) -> Option<&'a RewardItem> {
    resolve_candidates(index, candidates, false)
}

pub(super) fn resolve_live_slot<'a>(index: &'a RewardIndex, candidates: &[String]) -> Option<&'a RewardItem> {
    resolve_candidates(index, candidates, true)
}

pub(super) fn resolve_saved_slot<'a>(index: &'a RewardIndex, candidates: &[String]) -> Option<&'a RewardItem> {
    resolve_candidates(index, candidates, true)
}

fn resolve_candidates<'a>(index: &'a RewardIndex, candidates: &[String], saved: bool) -> Option<&'a RewardItem> {
    let mut matched = candidates.iter().filter_map(|title| index.find(title));
    let Some(first) = matched.next() else {
        return saved.then(|| index.recover_prime_blueprint(candidates)).flatten();
    };
    matched
        .all(|item| match (&first.item_id, &item.item_id) {
            (Some(first), Some(other)) => first == other,
            _ => first == item,
        })
        .then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    #[ignore = "exports a local signed catalogue to the synthetic OCR generator"]
    fn export_ocr_labels() {
        let source = std::env::var_os("WFHELPER_REPLAY_REWARD_CATALOG").expect("catalogue path");
        let output = std::env::var_os("WFHELPER_OCR_LABELS").expect("output path");
        let data: serde_json::Value = serde_json::from_slice(&std::fs::read(source).unwrap()).unwrap();
        let catalog = Catalog::parse(&data).unwrap();
        let names = crate::catalog_apply::Names::new(&data).unwrap();
        let index = localized_index(&catalog, Some(&names));
        let mut rows = std::collections::BTreeMap::new();
        for relic in catalog.all().filter_map(|id| catalog.get(id)) {
            for reward in &relic.rewards {
                let id = reward.item_id.as_deref().expect("missing reward ID");
                if rows.contains_key(id) { continue; }
                let en = reward.name.as_str();
                // Names falls back to English when a dictionary key is missing.
                // Do not count those fallback strings as French coverage.
                let item = &data["items"][id];
                let product = item["product"].as_str().and_then(|key| data["items"].get(key));
                let fr = product.unwrap_or(item)["key"].as_str()
                    .and_then(|key| data["languages"]["fr"][key].as_str())
                    .filter(|value| !value.trim().is_empty())
                    .and_then(|_| names.french(id))
                    .map(reward_text)
                    .map(|label| en.strip_suffix(label).filter(|prefix| prefix.ends_with("X ")).map_or(label, |_| en));
                for title in [Some(en), fr].into_iter().flatten() {
                    assert_eq!(index.find(title).and_then(|hit| hit.item_id.as_deref()), Some(id), "{title}");
                }
                let aliases = if fr.is_none() {
                    RewardIndex::french_prime_parts(en).into_iter()
                        .filter(|s| index.find(s).and_then(|hit| hit.item_id.as_deref()) == Some(id))
                        .collect::<Vec<_>>()
                } else { vec![] };
                rows.insert(id, serde_json::json!({ "id": id, "en": en, "fr": fr, "aliases": aliases }));
            }
        }
        assert!(!rows.is_empty());
        let labels: Vec<_> = rows.into_values().collect();
        println!("OCR labels: {} EN, {} FR", labels.len(), labels.iter().filter(|row| row["fr"].is_string()).count());
        std::fs::write(output, serde_json::to_vec(&labels).unwrap()).unwrap();
    }

    #[test]
    fn new_catalogue_reward_matches_its_translated_blueprint_without_an_item_override() {
        let data = serde_json::json!({
            "items": {
                "/Lotus/Recipe/New": {"name":"Fixture Blueprint","product":"/Lotus/Product","key":""},
                "/Lotus/Product": {"name":"Fixture","product":"","key":"name"}
            },
            "languages":{"fr":{"name":"<ARCHWING> Ténacité Prime","/Lotus/Language/Items/BlueprintAndItem":"|ITEM| (Schéma)"}},
            "relics":[{"uniqueName":"/Lotus/Test/New","name":"Lith X1 Intact","rewards":[
                {"chance":10,"item":{"name":"Fixture Blueprint","uniqueName":"/Lotus/Recipe/New"}}
            ]}]
        });
        let names = crate::catalog_apply::Names::new(&data).unwrap();
        let index = localized_index(&Catalog::parse(&data).unwrap(), Some(&names));
        for title in ["Ténacité Prime (Schéma)", "Fixture Blueprint"] {
            assert_eq!(index.find(title).unwrap().item_id.as_deref(), Some("/Lotus/Recipe/New"));
        }
    }

    #[test]
    fn resolves_one_catalog_match_but_rejects_disagreement() {
        let catalog = Catalog::parse(&serde_json::json!([
            {"uniqueName":"/Lotus/Projection","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Fixture Part","uniqueName":"/Lotus/Fixture"}},
                {"chance":11,"item":{"name":"Other Part","uniqueName":"/Lotus/Other"}}
            ]}
        ]))
        .unwrap();
        let index = RewardIndex::from_catalog(&catalog);
        assert_eq!(
            resolve_slot(&index, &["Fixture Par".into(), "Fixture Part".into()])
                .and_then(|item| item.item_id.as_deref()),
            Some("/Lotus/Fixture")
        );
        assert!(resolve_slot(&index, &["Fixture Part".into(), "Other Part".into()]).is_none());
    }

    #[test]
    fn saved_capture_recovers_consistent_deletions_only_for_a_unique_reward() {
        let catalog = |other: Option<&str>| {
            let mut rewards = vec![serde_json::json!({"chance":2,"item":{
                "name":"Grendel Prime Blueprint","uniqueName":"/Lotus/Fixture/Grendel"
            }})];
            if let Some(name) = other {
                rewards.push(serde_json::json!({"chance":11,"item":{
                    "name": name,"uniqueName":"/Lotus/Fixture/Other"
                }}));
            }
            Catalog::parse(&serde_json::json!([{"uniqueName":"/Lotus/Test/Relic",
                "name":"Lith X1 Intact","rewards":rewards}])).unwrap()
        };
        let index = RewardIndex::from_catalog(&catalog(None));
        let readings = ["Gren el Prime Blueprin".to_owned(), "Grende Prime Blueprin".to_owned()];
        assert_eq!(resolve_saved_slot(&index, &readings).unwrap().name, "Grendel Prime Blueprint");
        assert!(resolve_slot(&index, &readings).is_none());
        assert!(resolve_saved_slot(&index, &readings[..1]).is_none());
        assert!(resolve_saved_slot(&index, &[readings[0].clone(), "Gren el Prime Blueprint".into()]).is_none());
        assert!(resolve_saved_slot(&index, &["Grende Prime".into(), "Grenel Prime".into()]).is_none());
        let ambiguous = RewardIndex::from_catalog(&catalog(Some("Gren Del Prime Blueprint")));
        assert!(resolve_saved_slot(&ambiguous, &readings).is_none());
    }

    #[test]
    fn resolves_english_and_french_slots_to_the_same_identity() {
        let catalog = Catalog::parse(&serde_json::json!([
            {"uniqueName":"/Lotus/Test/Relic","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Rhino Prime Blueprint","uniqueName":"/Lotus/Test/Rhino"}},
                {"chance":11,"item":{"name":"Mag Prime Blueprint","uniqueName":"/Lotus/Test/Mag"}}
            ]}
        ])).unwrap();
        let index = RewardIndex::with_names(&catalog, |id| {
            if id == "/Lotus/Test/Rhino" { "Schéma de Rhino Prime" } else { "Schéma de Mag Prime" }
        });
        for titles in [
            ["Rhino Prime Blueprint", "Mag Prime Blueprint", "Unrecognized"],
            ["SCHE\u{301}MA DE RHINO PRIME", "Schéma de Mag Prime", "Schéma incomplet"],
        ] {
            let ids = titles.map(|title| resolve_slot(&index, &[title.to_owned()])
                .and_then(|item| item.item_id.as_deref()));
            assert_eq!(ids, [Some("/Lotus/Test/Rhino"), Some("/Lotus/Test/Mag"), None]);
        }
    }

    #[test]
    fn derives_weapon_blueprint_label_from_exact_set_membership() {
        let catalog = Catalog::parse(&serde_json::json!([
            {"uniqueName":"/Lotus/Test/Relic","name":"Lith X1 Intact","rewards":[
                {"chance":10,"item":{"name":"Dual Zoren Prime Blueprint",
                    "uniqueName":"/Lotus/Types/Recipes/Weapons/DualZorenPrimeBlueprint"}},
                {"chance":10,"item":{"name":"Dual Zoren Prime Blade",
                    "uniqueName":"/Lotus/Types/Recipes/Weapons/WeaponParts/DualZorenPrimeBlade"}}
            ]}
        ])).unwrap();
        let index = reward_index(&catalog);
        assert_eq!(
            index.find("Doubles Zorens Prime (Schéma)").unwrap().item_id.as_deref(),
            Some("/Lotus/Types/Recipes/Weapons/DualZorenPrimeBlueprint")
        );
        assert_eq!(
            index.find("Doubles Zorens Prime - Lame").unwrap().item_id.as_deref(),
            Some("/Lotus/Types/Recipes/Weapons/WeaponParts/DualZorenPrimeBlade")
        );
        assert!(index.find("Doubles Zorens Prime").is_none());
    }

    #[test]
    fn resolves_french_prime_component_by_catalogue_not_by_warframe_name() {
        let catalog = Catalog::parse(&serde_json::json!([
            {"uniqueName":"/Lotus/Test/Relic","name":"Lith X1 Intact","rewards":[
                {"chance":10,"item":{"name":"Fixture Model Prime Neuroptics Blueprint",
                    "uniqueName":"/Lotus/Types/Recipes/WarframeRecipes/FixtureModelPrimeHelmetBlueprint"}},
                {"chance":10,"item":{"name":"Fixture Model Prime Systems Blueprint",
                    "uniqueName":"/Lotus/Types/Recipes/WarframeRecipes/FixtureModelPrimeSystemsBlueprint"}}
            ]}
        ])).unwrap();
        let index = reward_index(&catalog);
        let id = |titles: &[&str]| {
            let readings = titles.iter().map(|title| (*title).to_owned()).collect::<Vec<_>>();
            resolve_live_slot(&index, &readings).and_then(|item| item.item_id.clone())
        };
        assert_eq!(
            id(&["Fixture Model P71ne - Neuroptiques (Schéma)"]).as_deref(),
            Some("/Lotus/Types/Recipes/WarframeRecipes/FixtureModelPrimeHelmetBlueprint")
        );
        assert_eq!(
            id(&["Fixture Model Prime Systèmes (Schéma)"]).as_deref(),
            Some("/Lotus/Types/Recipes/WarframeRecipes/FixtureModelPrimeSystemsBlueprint")
        );
        assert_eq!(
            id(&["Fixture Model PrimèWSystèmes (Schéma)"]).as_deref(),
            Some("/Lotus/Types/Recipes/WarframeRecipes/FixtureModelPrimeSystemsBlueprint")
        );
        assert!(id(&["Fixture Prime Systèmes (Schéma)"]).is_none());
        assert!(id(&["Fixture Model Prime (Schéma)"]).is_none());
        assert!(id(&["Fixture Model Prime Systèmes (Schéma)",
            "Fixture Model P71ne Neuroptiques (Schéma)"]).is_none());
    }

    #[test]
    fn missing_french_recipe_labels_use_only_exact_warframe_blueprint_aliases() {
        const RHINO: &str = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeBlueprint";
        const MAG: &str = "/Lotus/Types/Recipes/WarframeRecipes/MagPrimeBlueprint";
        const WEAPON: &str = "/Lotus/Types/Recipes/Weapons/FixturePrimeBlueprint";
        let catalog = Catalog::parse(&serde_json::json!([
            {"uniqueName":"/Lotus/Test/Relic","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Rhino Prime Blueprint","uniqueName":RHINO}},
                {"chance":11,"item":{"name":"Mag Prime Blueprint","uniqueName":MAG}},
                {"chance":11,"item":{"name":"Fixture Prime Blueprint","uniqueName":WEAPON}}
            ]}
        ])).unwrap();
        let aliases = french_prime_blueprint_labels(&catalog);
        let index = RewardIndex::with_names(&catalog, |id| {
            aliases.get(id).map(String::as_str).unwrap_or_else(|| item_name(id))
        });
        for (en, fr, id) in [
            ("Rhino Prime Blueprint", "Schéma de Rhino Prime", RHINO),
            ("Mag Prime Blueprint", "Schéma de Mag Prime", MAG),
        ] {
            for label in [en, fr] {
                assert_eq!(index.find(label).and_then(|item| item.item_id.as_deref()), Some(id));
            }
        }
        assert!(index.find("Schéma de Fixture Prime").is_none());
        assert!(index.find("Schéma de Rhino Prim").is_none());
    }
}

#[tauri::command]
pub(crate) async fn reward_capture_preview(
    window: tauri::Window,
    slots: Option<Vec<Slot>>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let content = slots
            .map(|slots| overlay_cards(slots).map(crate::overlay_view::PanelContent::Rewards))
            .transpose()?;
        crate::overlay_view::show_native_preview(
            window,
            content,
            crate::overlay_view::OverlayPanel::Relics,
        )
        .await
    }
    #[cfg(not(windows))]
    {
        let _ = (window, slots);
        Err("L’aperçu natif est disponible sous Windows.".into())
    }
}

#[cfg(windows)]
pub(crate) fn overlay_cards(
    slots: Vec<Slot>,
) -> Result<wfhelper_rust::overlay::RewardCards, String> {
    use wfhelper_rust::overlay::{RewardCard, RewardCards};

    let cards = slots
        .into_iter()
        .map(|slot| RewardCard {
            name: slot.name.and_then(|name| {
                let name: String = name
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(72)
                    .collect();
                (!name.trim().is_empty()).then_some(name)
            }),
            platinum: slot.platinum,
            ducats: slot.ducats,
            owned: slot.owned,
            part_progress: slot.part_progress,
            set_progress: slot.set_progress,
        })
        .collect();
    RewardCards::new(cards).ok_or_else(|| "Aucune récompense reconnue à afficher.".to_owned())
}

#[tauri::command]
pub(crate) async fn scan_reward_image(
    app: tauri::AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<Vec<Slot>, String> {
    if !cfg!(windows) {
        return Err("La lecture des captures est disponible sous Windows.".into());
    }
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Image binaire attendue.".into());
    };
    crate::reward_ocr::validate_image(bytes)?;
    let count = request.headers().get("x-reward-count").and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
        .ok_or("Nombre de cartes invalide.")?;
    let language = request.headers().get("x-reward-language")
        .and_then(|value| value.to_str().ok()).map(str::to_owned);
    let bytes = bytes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let titles = crate::reward_ocr::recognize_image_candidates(&bytes, count, language.as_deref())?;
        prepare_catalog(&app)?;
        project_layouts_with(&app, vec![titles], resolve_saved_slot)
            .map(|mut layouts| layouts.pop().unwrap_or_default())
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn prepare_catalog(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<Library>>();
    let mut library = state.lock().map_err(|error| error.to_string())?;
    let needs_catalog = library.catalog.is_none();
    let needs_components = library.components.is_empty();
    if needs_catalog || needs_components {
        drop(library);
        let catalog = needs_catalog
            .then(|| fetch_json(CATALOG).and_then(|value| Catalog::parse(&value)))
            .transpose()?;
        let components = needs_components
            .then(|| fetch_json(COMPONENTS).ok())
            .flatten();
        library = state.lock().map_err(|error| error.to_string())?;
        if let Some(catalog) = catalog {
            library.catalog.get_or_insert(catalog);
        }
        if let Some(rows) = components.as_ref().and_then(|value| value.as_array()).filter(|_| library.components.is_empty()) {
            library.components.extend(rows.iter().filter_map(|row| {
                let id = row["uniqueName"].as_str()?;
                let image = row["imageName"].as_str().and_then(crate::public_image);
                Some((id.into(), (image, row["ducats"].as_u64())))
            }));
        }
    }
    Ok(())
}

fn french_prime_blueprint_labels(catalog: &Catalog) -> std::collections::BTreeMap<&str, String> {
    let mut aliases = std::collections::BTreeMap::new();
    for relic in catalog.all().filter_map(|id| catalog.get(id)) {
        for reward in &relic.rewards {
            let Some(id) = reward.item_id.as_deref() else { continue };
            if !id.starts_with("/Lotus/Types/Recipes/WarframeRecipes/") {
                if reward.name.ends_with(" Prime Blueprint") {
                    if let Some(name) = crate::inventory_sets::prime_weapon_blueprint_name(id) {
                        aliases.entry(id).or_insert_with(|| format!("{name} (Schéma)"));
                    }
                }
                continue;
            }
            if let Some((name, component)) = reward.name.split_once(" Prime ") {
                let translated = match component {
                    "Chassis Blueprint" => "Châssis",
                    "Neuroptics Blueprint" => "Neuroptiques",
                    "Systems Blueprint" => "Systèmes",
                    _ => "",
                };
                if !translated.is_empty() {
                    aliases.entry(id).or_insert_with(|| format!("{name} Prime - {translated} (Schéma)"));
                } else if component == "Blueprint" {
                    let local = item_name(id);
                    if local == id.rsplit('/').next().unwrap_or(id) || local == "Blueprint" {
                        aliases.entry(id).or_insert_with(|| format!("Schéma de {name} Prime"));
                    }
                }
            }
        }
    }
    aliases
}

pub(crate) fn project_layouts(
    app: &tauri::AppHandle,
    layouts: Vec<Vec<Vec<String>>>,
) -> Result<Vec<Vec<Slot>>, String> {
    project_layouts_with(app, layouts, resolve_live_slot)
}

#[cfg(test)]
pub(crate) fn reward_index(catalog: &Catalog) -> RewardIndex {
    localized_index(catalog, None)
}

// An inline equipment icon is rendered graphically, never as literal angle brackets.
fn reward_text(label: &str) -> &str {
    label.strip_prefix('<').and_then(|rest| rest.split_once('>'))
        .filter(|(icon, text)| !icon.is_empty() && icon.bytes().all(|c| c.is_ascii_uppercase() || c == b'_')
            && !text.trim().is_empty())
        .map_or(label, |(_, text)| text.trim())
}

pub(crate) fn localized_index(catalog: &Catalog, names: Option<&crate::catalog_apply::Names>) -> RewardIndex {
    const VERIFIED_FRENCH_REWARDS: &[(&str, &str)] = &[
        (
            "/Lotus/Types/Recipes/Weapons/WeaponParts/SteflosPrimeStock",
            "Steflos Prime - Crosse",
        ),
    ];
    let french_blueprints = french_prime_blueprint_labels(catalog);
    RewardIndex::with_names(catalog, |id| {
        names.and_then(|labels| labels.french(id)).map(reward_text).or_else(|| VERIFIED_FRENCH_REWARDS
            .iter()
            .find_map(|&(key, label)| (key == id).then_some(label)))
            .or_else(|| french_blueprints.get(id).map(String::as_str))
            .unwrap_or_else(|| item_name(id))
    })
}

fn project_layouts_with(
    app: &tauri::AppHandle,
    layouts: Vec<Vec<Vec<String>>>,
    resolve: for<'a> fn(&'a RewardIndex, &[String]) -> Option<&'a RewardItem>,
) -> Result<Vec<Vec<Slot>>, String> {
    let state = app.state::<Mutex<Library>>();
    let mut library = state.lock().map_err(|error| error.to_string())?;
    let _ = refresh_inventory(&mut library);
    if library.reward_index.is_none() {
        let catalog = library.catalog.as_ref().ok_or("Catalogue indisponible.")?;
        library.reward_index = Some(localized_index(catalog, library.public_catalog.names.as_deref()));
    }
    let index = library.reward_index.as_ref().ok_or("Index indisponible.")?;
    let quotes = app.state::<crate::market_view::RewardQuotes>();
    let quote_time = std::time::Instant::now();
    let held = library.inventory.modified().map(|_| {
        library
            .inventory
            .rows
            .iter()
            .filter(|(_, _, amount)| *amount > 0)
            .map(|(_, id, _)| id.as_str())
            .collect()
    });
    let progress = held.as_ref().map(|_| crate::inventory_sets::RewardSetProgress::new(&library.inventory));
    let project = |titles: Vec<Vec<String>>| {
        titles
            .into_iter()
            .map(|candidates| {
                let item = resolve(index, &candidates);
                let id = item.and_then(|item| item.item_id.as_deref());
                let owned = crate::reward_owned(held.as_ref(), id);
                let progress = progress.as_ref().and_then(|progress| progress.get(id?));
                Slot {
                    item_id: id.map(str::to_owned),
                    name: item.map(|item| item.name.clone()),
                    ducats: item
                        .and_then(|item| item.ducats)
                        .or_else(|| library.components.get(id?).and_then(|(_, ducats)| *ducats)),
                    owned,
                    part_progress: progress.map(|(part, _)| part),
                    set_progress: progress.map(|(_, set)| set),
                    platinum: id.and_then(|id| quotes.price(id, quote_time)),
                    text: candidates.into_iter().next(),
                }
            })
            .collect()
    };
    let projected: Vec<Vec<Slot>> = layouts.into_iter().map(project).collect();
    #[cfg(windows)]
    let projected = {
        let mut projected = projected;
        let public_prices = crate::relic_picker::reward_prices(
            app,
            projected.iter().flatten().filter_map(|slot| {
                if slot.platinum.is_some() {
                    return None;
                }
                slot.item_id.clone()
            }),
        );
        for slot in projected.iter_mut().flatten() {
            if slot.platinum.is_none() {
                slot.platinum = slot
                    .item_id
                    .as_ref()
                    .and_then(|id| public_prices.get(id))
                    .copied();
            }
        }
        projected
    };
    Ok(projected)
}
