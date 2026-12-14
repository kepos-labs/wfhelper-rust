//! Hot-swap only validated public data. Inventory revisions and the user's recipe
//! selection have independent lifetimes and must survive catalogue updates.
use crate::{catalog_cache, foundry_view, item_catalog, public_image, Library};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io::Read,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use wfhelper_rust::{goal_file, recipes};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    #[default]
    Public,
    Manual,
    Legacy,
}

#[derive(Default, Clone, Serialize)]
pub(crate) struct Status {
    etag: Option<String>,
    pep: Option<String>,
    wfcd: Option<String>,
    generated_at: Option<u64>,
    recipes: usize,
    relics: usize,
    components: usize,
    items: usize,
    manual_recipes: bool,
    equipment_pending: bool,
    refreshing: bool,
    error: Option<String>,
}

#[derive(Default)]
pub(crate) struct State {
    status: Status,
    pub(crate) origin: Origin,
    pub(crate) names: Option<Arc<Names>>,
}

// Share one ID index across all languages. Drop the JSON dictionaries after
// joining their translated strings to the canonical IDs.
pub(crate) struct Names {
    ids: Vec<String>,
    labels: BTreeMap<String, Labels>,
}

// Keep one UTF-8 buffer per language instead of a heap allocation per name.
#[derive(Default)]
struct Labels {
    text: String,
    ends: Vec<usize>,
}

impl Labels {
    fn get(&self, index: usize) -> &str {
        let start = if index == 0 { 0 } else { self.ends[index - 1] };
        &self.text[start..self.ends[index]]
    }
}

impl Names {
    pub(crate) fn new(data: &Value) -> Result<Self, String> {
        let items = data["items"].as_object().ok_or("Objets absents")?;
        let languages = data["languages"]
            .as_object()
            .ok_or("Traductions absentes")?;
        let mut labels = BTreeMap::new();
        let mut ids: Vec<_> = items.keys().cloned().collect();
        ids.sort_unstable();
        for (code, dict) in languages {
            let pattern = dict["/Lotus/Language/Items/BlueprintAndItem"]
                .as_str()
                .ok_or("Motif de schéma absent")?;
            let translated = |item: &Value| {
                let key = item["key"].as_str().unwrap_or_default();
                let text = dict[key]
                    .as_str()
                    .or_else(|| item["name"].as_str())
                    .unwrap_or_default();
                if code == "en" || dict[key].is_null() {
                    if let Some((tag, rest)) =
                        text.strip_prefix('<').and_then(|s| s.split_once('>'))
                    {
                        if (1..=24).contains(&tag.len()) && !rest.trim().is_empty() {
                            return rest.trim().to_owned();
                        }
                    }
                }
                text.to_owned()
            };
            let mut rows = Labels::default();
            for id in &ids {
                let item = &items[id];
                let title = match item["product"].as_str().and_then(|id| items.get(id)) {
                    Some(product) => pattern.replacen("|ITEM|", &translated(product), 1),
                    None => translated(item),
                };
                rows.text.push_str(&title);
                rows.ends.push(rows.text.len());
            }
            rows.text.shrink_to_fit();
            rows.ends.shrink_to_fit();
            labels.insert(code.clone(), rows);
        }
        Ok(Self {
            ids,
            labels,
        })
    }

    fn extend(&self, language: &str, output: &mut BTreeMap<String, String>) {
        if let Some(labels) = self.labels.get(language).or_else(|| self.labels.get("en")) {
            output.extend(self.ids.iter().enumerate().map(|(i,id)| (id.clone(), labels.get(i).to_owned())));
        }
    }

    pub(crate) fn french(&self, id: &str) -> Option<&str> {
        let index = self.ids.binary_search_by(|key| key.as_str().cmp(id)).ok()?;
        Some(self.labels.get("fr")?.get(index))
    }
}

pub(crate) fn localized_names(
    app: &AppHandle,
    language: &str,
) -> Result<BTreeMap<String, String>, String> {
    let state = app.state::<Mutex<Library>>();
    let names = state
        .lock()
        .map_err(|e| e.to_string())?
        .public_catalog
        .names
        .clone();
    let mut output = item_catalog::ItemNames::new(language)
        .display_names()
        .into_iter()
        .map(|(id, name)| (id.to_owned(), name))
        .collect();
    if let Some(names) = names {
        names.extend(language, &mut output);
    }
    Ok(output)
}

// Existing caches had no provenance. Keep non-matching recipes until an
// explicit public reload. Persist source and payload in one atomic operation.
pub(crate) fn read_recipes(path: &Path) -> Result<Option<(recipes::RecipeBook, Origin)>, String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(goal_file::RECIPE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > goal_file::RECIPE_LIMIT {
        return Err("Catalogue de recettes supérieur à 8 Mio".into());
    }
    let data: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let origin = match data["wfhelperSource"].as_str() {
        Some("public") => Origin::Public,
        Some("manual") => Origin::Manual,
        _ => Origin::Legacy,
    };
    let book = recipes::parse_recipe_export(&data)?;
    if book.is_empty() {
        return Err("Le catalogue ne contient aucune recette.".into());
    }
    Ok(Some((book, origin)))
}

pub(crate) fn save_recipes(
    library: &mut Library,
    bytes: &[u8],
    origin: Origin,
) -> Result<(), String> {
    let path = goal_file::recipe_cache_path().ok_or("Dossier du catalogue indisponible")?;
    let book = persist_recipes(&path, bytes, origin)?;
    library.recipes = Some(book);
    library.public_catalog.origin = origin;
    Ok(())
}

fn persist_recipes(
    path: &Path,
    bytes: &[u8],
    origin: Origin,
) -> Result<recipes::RecipeBook, String> {
    if bytes.len() as u64 > goal_file::RECIPE_LIMIT {
        return Err("Catalogue de recettes supérieur à 8 Mio".into());
    }
    let mut data: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let rows = if data.get("ExportRecipes").is_some() {
        data["ExportRecipes"].take()
    } else {
        data
    };
    let source = if origin == Origin::Manual {
        "manual"
    } else {
        "public"
    };
    let wrapped = serde_json::to_vec(&json!({"ExportRecipes":rows, "wfhelperSource":source}))
        .map_err(|e| e.to_string())?;
    goal_file::persist_recipe_cache(path, &wrapped)
}

#[tauri::command]
pub(crate) async fn catalog_status(app: AppHandle) -> Result<Status, String> {
    tauri::async_runtime::spawn_blocking(move || status(&app))
        .await
        .map_err(|e| e.to_string())?
}

fn status(app: &AppHandle) -> Result<Status, String> {
    let state = app.state::<Mutex<Library>>();
    let library = state.lock().map_err(|e| e.to_string())?;
    let mut status = library.public_catalog.status.clone();
    status.manual_recipes = library.public_catalog.origin != Origin::Public;
    Ok(status)
}

pub(crate) fn notify(app: &AppHandle) {
    if let Ok(status) = status(app) {
        let _ = app.emit("catalog-updated", status);
    }
}

// WFCD often prices the crafted component while inventory holds its blueprint.
// Keep this projection tied to the signed catalogue, independent of manual recipes.
fn add_blueprint_ducats(
    items: &Value,
    prime_products: &BTreeMap<String, String>,
    components: &mut BTreeMap<String, (Option<String>, Option<u64>)>,
) {
    let Some(items) = items.as_object() else { return };
    let links: Vec<_> = items.iter()
        .filter_map(|(id, item)| Some((id, item["product"].as_str().filter(|s| !s.is_empty())?)))
        .chain(prime_products.iter().map(|(id, product)| (id, product.as_str())))
        .filter_map(|(id, product)| Some((id, components.get(product)?.1.filter(|n| *n > 0)?)))
        .collect();
    for (id, value) in links {
        let entry = components.entry(id.clone()).or_default();
        if entry.1.unwrap_or(0) == 0 {
            entry.1 = Some(value);
        }
    }
}

fn install(app: &AppHandle, catalog: catalog_cache::Catalog) -> Result<(), String> {
    let catalog_cache::Catalog { data, etag, recipes, relics, equipment } = catalog;
    let names = Arc::new(Names::new(&data)?);
    let mut components: BTreeMap<_, _> = data["components"]
        .as_array()
        .ok_or("Composants absents")?
        .iter()
        .filter_map(|row| {
            let id = row["uniqueName"].as_str()?.to_owned();
            let image = row["imageName"].as_str().and_then(public_image);
            Some((id, (image, row["ducats"].as_u64())))
        })
        .collect();
    let mut status = Status {
        etag: Some(etag),
        generated_at: data["generated_at"].as_u64(),
        pep: data["pep"].as_str().map(str::to_owned),
        wfcd: data["wfcd"].as_str().map(str::to_owned),
        recipes: recipes.len(),
        relics: relics.len(),
        components: components.len(),
        items: names.ids.len(),
        ..Status::default()
    };
    let empty = BTreeMap::new();
    let products = equipment.as_ref().map_or(&empty, |graph| &graph.prime_products);
    add_blueprint_ducats(&data["items"], products, &mut components);
    drop(data);
    let state = app.state::<Mutex<Library>>();
    let mut library = state.lock().map_err(|e| e.to_string())?;
    let previous = &library.public_catalog.status;
    if previous.etag == status.etag || previous.generated_at > status.generated_at {
        return Ok(());
    }
    status.refreshing = previous.refreshing;
    if let Some(graph) = equipment {
        if crate::equipment_catalog::active().is_none() && !graph.syndicates.is_null() {
            wfhelper_rust::syndicates::activate_ranks(&graph.syndicates)?;
        }
        status.equipment_pending = crate::equipment_catalog::activate(graph);
    }
    // Respect an import made while the worker was downloading or projecting.
    // A corrupt legacy file cannot replace the verified book. Keep the
    // original file intact even if it is unreadable.
    let _ = foundry_view::catalog(&mut library);
    apply_recipes(&mut library, recipes);
    library.catalog = Some(relics);
    library.reward_index = None;
    library.components = components;
    library.public_catalog.names = Some(names);
    library.public_catalog.status = status;
    Ok(())
}

fn apply_recipes(library: &mut Library, recipes: recipes::RecipeBook) {
    let origin = library.public_catalog.origin;
    if origin == Origin::Public
        || (origin == Origin::Legacy && library.recipes.as_ref() == Some(&recipes))
    {
        library.recipes = Some(recipes);
        library.public_catalog.origin = Origin::Public;
    }
}

fn cache_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_cache_dir()
        .map(|p| p.join("catalog"))
        .map_err(|e| e.to_string())
}

pub(crate) fn select_public(app: &AppHandle) -> Result<(), String> {
    let dir = cache_dir(app)?;
    let (updated, error) = match catalog_cache::refresh(&dir) {
        Ok(updated) => (updated, None),
        Err(error) => (None, Some(error)),
    };
    let bytes = if let Some(public) = updated.or_else(|| catalog_cache::load(&dir)) {
        let bytes = serde_json::to_vec(&public.data["recipes"]).map_err(|e| e.to_string())?;
        install(app, public)?;
        bytes
    } else {
        foundry_view::public_recipe_bytes()?
    };
    {
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|e| e.to_string())?;
        save_recipes(&mut library, &bytes, Origin::Public)?;
        library.public_catalog.status.error = error;
    }
    notify(app);
    Ok(())
}

fn synchronize(app: &AppHandle) -> Result<(), String> {
    let dir = cache_dir(app)?;
    if status(app)?.etag.is_none() {
        if let Some(cache) = catalog_cache::load(&dir) {
            install(app, cache)?;
            notify(app);
        }
    }
    if let Some(updated) = catalog_cache::refresh(&dir)? {
        install(app, updated)?;
    } else if status(app)?.etag.is_none() {
        let cache = catalog_cache::load(&dir).ok_or("Catalogue du serveur illisible")?;
        install(app, cache)?;
    }
    Ok(())
}

pub(crate) fn start(app: AppHandle) {
    std::thread::spawn(move || loop {
        let state = app.state::<Mutex<Library>>();
        let Ok(mut library) = state.lock() else { break };
        library.public_catalog.status.refreshing = true;
        drop(library);
        notify(&app);
        let result = synchronize(&app);
        let Ok(mut library) = state.lock() else { break };
        library.public_catalog.status.refreshing = false;
        library.public_catalog.status.error = result.err();
        drop(library);
        notify(&app);
        std::thread::sleep(Duration::from_secs(6 * 3600));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_blueprints_use_the_product_id_and_the_selected_language_template() {
        let names = Names::new(&json!({
            "items": {
                "/NewBlueprint": {"name":"Ore Blueprint","product":"/Ore","key":""},
                "/Ore":{"name":"Ore","product":"","key":"k"},
                "/Other":{"name":"Alloy","product":"","key":"missing"}
            },
            "languages":{
                "fr":{"k":"Minerai","/Lotus/Language/Items/BlueprintAndItem":"|ITEM| (Schéma)"},
                "es":{"k":"Mineral","/Lotus/Language/Items/BlueprintAndItem":"Plano de |ITEM|"}
            }
        }))
        .unwrap();
        let mut output = BTreeMap::from([("/Old".to_owned(), "Ancien".to_owned())]);
        names.extend("fr", &mut output);
        assert_eq!(output["/NewBlueprint"], "Minerai (Schéma)");
        assert_eq!(output["/Other"], "Alloy");
        assert_eq!(output["/Old"], "Ancien");
        names.extend("es", &mut output);
        assert_eq!(output["/NewBlueprint"], "Plano de Mineral");
    }

    #[test]
    fn explicit_import_survives_restart_and_a_new_public_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recipes.json");
        let bytes = br#"{"/Bp":{"resultType":"/Ore","buildPrice":5,"ingredients":[]}}"#;
        let public = || {
            recipes::parse_recipe_export(&json!({
                "/Bp":{"resultType":"/Ore","buildPrice":8,"ingredients":[]}
            }))
            .unwrap()
        };
        for origin in [Origin::Manual, Origin::Public, Origin::Legacy] {
            if origin == Origin::Legacy {
                goal_file::persist_recipe_cache(&path, bytes).unwrap();
            } else {
                persist_recipes(&path, bytes, origin).unwrap();
            }
            assert!(persist_recipes(&path, b"{}", Origin::Manual).is_err());
            let (book, loaded) = read_recipes(&path).unwrap().unwrap();
            let mut library = Library::default();
            library.public_catalog.origin = loaded;
            library.recipes = Some(book);
            apply_recipes(&mut library, public());
            assert_eq!(
                library.recipes.unwrap()["/Bp"].credits,
                if origin == Origin::Public { 8 } else { 5 }
            );
        }
    }
}

#[test]
fn blueprint_ducats_follow_exact_products_without_overwriting_direct_values() {
    let mut parts = BTreeMap::from([
        ("part".into(), (None, Some(45))),
        ("direct".into(), (None, Some(15))),
    ]);
    add_blueprint_ducats(&json!({
        "blueprint": {"product":"part"}, "direct": {"product":"part"},
        "unknown": {"name":"part"}, "other": {"product":"blueprint"}
    }), &BTreeMap::from([("newBlueprint".into(), "part".into())]), &mut parts);
    assert_eq!(parts["newBlueprint"].1, Some(45));
    assert_eq!(parts["blueprint"].1, Some(45));
    assert_eq!(parts["direct"].1, Some(15));
    assert_eq!(parts.len(), 4);
}
