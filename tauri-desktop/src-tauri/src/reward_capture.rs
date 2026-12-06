use crate::{fetch_json, item_name, refresh_inventory, Library, CATALOG, COMPONENTS};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;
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
}

fn resolve_slot<'a>(index: &'a RewardIndex, candidates: &[String]) -> Option<&'a RewardItem> {
    let mut matched = candidates.iter().filter_map(|title| index.find(title));
    let first = matched.next()?;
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
}

#[tauri::command]
pub(crate) async fn reward_capture_preview(
    window: tauri::Window,
    slots: Option<Vec<Slot>>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let content = slots
            .map(|slots| {
                overlay_body(&slots).map(|body| ("Aperçu · Récompenses de fissure".into(), body))
            })
            .transpose()?;
        crate::overlay_view::show_native_preview(window, content).await
    }
    #[cfg(not(windows))]
    {
        let _ = (window, slots);
        Err("L’aperçu natif est disponible sous Windows.".into())
    }
}

#[cfg(windows)]
pub(crate) fn overlay_body(slots: &[Slot]) -> Result<String, String> {
    if !(1..=4).contains(&slots.len()) || slots.iter().all(|slot| slot.name.is_none()) {
        return Err("Aucune récompense reconnue à afficher.".to_owned());
    }
    let lines = slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let name: String = slot
                .name
                .as_deref()
                .unwrap_or("Non identifiée")
                .chars()
                .filter(|ch| !ch.is_control())
                .take(72)
                .collect();
            let stock = match slot.owned {
                Some(true) => " · En stock",
                Some(false) => " · Hors stock",
                None => "",
            };
            let value = slot
                .ducats
                .map(|value| format!(" · {value} ducats"))
                .unwrap_or_default();
            let price = slot
                .platinum
                .filter(|price| price.is_finite() && *price > 0.0)
                .map(|price| {
                    format!(
                        " · ~{} p",
                        format!("{price:.1}")
                            .trim_end_matches(".0")
                            .replace('.', ",")
                    )
                })
                .unwrap_or_default();
            format!("{} · {name}{price}{value}{stock}", index + 1)
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(lines)
}

#[tauri::command]
pub(crate) async fn scan_reward_capture(
    window: tauri::WebviewWindow,
    count: usize,
) -> Result<Option<Vec<Slot>>, String> {
    if !(1..=4).contains(&count) {
        return Err("Indique entre une et quatre cartes.".into());
    }
    if !cfg!(windows) {
        return Err("La lecture des captures est disponible sous Windows.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choisir une capture de fin de fissure")
            .add_filter("Captures", &["png", "jpg", "jpeg", "bmp"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|error| error.to_string())?;
        let titles = crate::reward_ocr::recognize_slot_candidates(&path, count)?;
        prepare_catalog(window.app_handle())?;
        project_layouts(window.app_handle(), vec![titles]).map(|mut layouts| layouts.pop())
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
        if let Some(rows) = components.as_ref().and_then(|value| value.as_array()) {
            library.components.extend(rows.iter().filter_map(|row| {
                let id = row["uniqueName"].as_str()?;
                let image = row["imageName"].as_str().and_then(crate::public_image);
                Some((id.into(), (image, row["ducats"].as_u64())))
            }));
        }
    }
    Ok(())
}

pub(crate) fn project_layouts(
    app: &tauri::AppHandle,
    layouts: Vec<Vec<Vec<String>>>,
) -> Result<Vec<Vec<Slot>>, String> {
    let state = app.state::<Mutex<Library>>();
    let mut library = state.lock().map_err(|error| error.to_string())?;
    let _ = refresh_inventory(&mut library);
    let catalog = library.catalog.as_ref().ok_or("Catalogue indisponible.")?;
    let index = RewardIndex::with_names(catalog, item_name);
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
    let project = |titles: Vec<Vec<String>>| {
        titles
            .into_iter()
            .map(|candidates| {
                let item = resolve_slot(&index, &candidates);
                let id = item.and_then(|item| item.item_id.as_deref());
                let owned = crate::reward_owned(held.as_ref(), id);
                Slot {
                    item_id: id.map(str::to_owned),
                    name: item.map(|item| item.name.clone()),
                    ducats: item
                        .and_then(|item| item.ducats)
                        .or_else(|| library.components.get(id?).and_then(|(_, ducats)| *ducats)),
                    owned,
                    platinum: id.and_then(|id| quotes.price(id, quote_time)),
                    text: candidates.into_iter().next(),
                }
            })
            .collect()
    };
    Ok(layouts.into_iter().map(project).collect())
}
