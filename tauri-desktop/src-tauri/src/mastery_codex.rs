use crate::history_view::{follow, inventory::{account_marker, write_json_atomically}};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::Manager;

static PROFILE: Mutex<follow::Follow> = Mutex::new(follow::Follow::new());
static ONLINE_CODEX: LazyLock<Mutex<OnlineCodexSession>> = LazyLock::new(Default::default);
const EXIMUS_SUFFIX: &str = "#leader";
const WILDLIFE_REQUIRED_SCANS: u64 = 20;
const ONLINE_REFRESH_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Default)]
struct OnlineCodexSession {
    last_attempt: Option<Instant>,
    last_success: Option<(String, Value)>,
    personal: Option<Value>,
    bound: bool,
    cache_checked_for: Option<String>,
    generation: u64,
}

impl OnlineCodexSession {
    fn set_preferred_profile(&mut self, path: &Path, account: Option<String>) -> Result<(), String> {
        let account = account.map(|id| id.trim().to_ascii_lowercase());
        if account.as_deref().is_some_and(|id| !valid_account_id(id)) {
            return Err("L’identifiant du profil doit contenir 24 caractères hexadécimaux.".into());
        }
        write_json_atomically(path, &json!({"accountId": account}))
            .map_err(|_| "Impossible d’enregistrer le réglage du profil Codex.".to_owned())?;
        self.forget();
        self.cache_checked_for = None;
        self.last_attempt = None;
        Ok(())
    }

    fn account_for_refresh(&self, account_id: Option<String>) -> Result<String, String> {
        match account_id {
            Some(id) if valid_account_id(&id) => Ok(id),
            Some(_) => Err("L’identifiant du profil doit contenir 24 caractères hexadécimaux.".into()),
            None => self.last_success.as_ref().map(|(id, _)| id.clone())
                .ok_or_else(|| "Consulte d’abord un profil Warframe.".into()),
        }
    }

    fn retry_after(&self, now: Instant) -> Duration {
        self.last_attempt.map_or(Duration::ZERO, |attempt| {
            ONLINE_REFRESH_INTERVAL.saturating_sub(now.saturating_duration_since(attempt))
        })
    }

    fn view_at(&self, now: Instant) -> Value {
        json!({
            "report": self.last_success.as_ref().map(|(_, report)| report),
            "retry_after_ms": self.retry_after(now).as_millis() as u64,
        })
    }


    fn forget(&mut self) {
        self.last_success = None;
        self.personal = None;
        self.bound = false;
        self.generation = self.generation.wrapping_add(1);
    }

    fn reconcile_binding(&mut self, account: Option<&str>) {
        if self.bound && self.last_success.as_ref().is_some_and(|(id, _)| Some(id.as_str()) != account) {
            self.forget();
        }
        if self.cache_checked_for.as_deref() != account {
            self.cache_checked_for = None;
        }
    }

    fn restore_bound_report(&mut self, path: &Path, account: &str) {
        if self.last_success.is_some() || self.cache_checked_for.as_deref() == Some(account) {
            return;
        }
        self.cache_checked_for = Some(account.to_owned());
        if let Some(mut report) = read_bound_report(path, account) {
            report["cached"] = json!(true);
            self.last_success = Some((account.to_owned(), report));
            self.bound = true;
        }
    }

    fn is_bound_refresh(&self, account: &str, active: Option<&str>, requested_binding: bool, manual: bool) -> bool {
        requested_binding || (Some(account) == active && (manual || self.bound))
    }

    fn finish(&mut self, account: &str, result: Result<Value, String>) -> Result<Value, String> {
        if self.last_success.as_ref().is_some_and(|(previous, _)| previous != account) {
            self.last_success = None;
            self.personal = None;
        }
        match result {
            Ok(report) => {
                self.last_success = Some((account.to_owned(), report.clone()));
                Ok(report)
            }
            Err(warning) => {
                let Some((_, report)) = &self.last_success else { return Err(warning) };
                let mut stale = report.clone();
                stale["warning"] = json!(warning);
                Ok(stale)
            }
        }
    }
}

fn valid_account_id(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileAssociation {
    account_id: String,
    hash: Option<String>,
}

fn read_association(path: &Path) -> Option<ProfileAssociation> {
    const LIMIT: u64 = 4096;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT { return None; }
    let value: ProfileAssociation = serde_json::from_slice(&bytes).ok()?;
    valid_account_id(&value.account_id).then_some(value)
}

fn bound_account(snapshot: &Path, inventory: &crate::Inventory) -> Option<String> {
    inventory.stamp_for(snapshot)?;
    let root = snapshot.parent()?.parent()?;
    let profile = read_association(&root.join("codex-profile.json"))?;
    let binding = read_association(&root.join("inventory-profile-binding.json"))?;
    if profile.account_id != binding.account_id || binding.hash.as_deref()? != inventory.snapshot_sha256()? {
        return None;
    }
    Some(profile.account_id)
}

fn local_association_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("codex-inventory-link.json"))
}

fn preferred_profile_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("codex-preferred-profile.json"))
}

fn preferred_profile(path: &Path) -> Option<String> {
    Some(read_association(path)?.account_id)
}

fn saved_profile(app: &tauri::AppHandle) -> Option<String> {
    preferred_profile(&preferred_profile_path(app)?)
}

fn select_codex_account(saved: Option<String>, inventory: impl FnOnce() -> Option<String>) -> Option<String> {
    saved.or_else(inventory)
}

fn selected_account(app: &tauri::AppHandle, library: &crate::Library) -> Option<String> {
    select_codex_account(saved_profile(app), || inventory_account(app, library))
}

#[tauri::command]
pub(crate) fn set_preferred_codex_profile(app: tauri::AppHandle, account_id: Option<String>) -> Result<(), String> {
    let path = preferred_profile_path(&app).ok_or("Dossier des réglages Codex indisponible.")?;
    ONLINE_CODEX.lock().map_err(|_| "Codex occupé.")?.set_preferred_profile(&path, account_id)
}

fn snapshot_account(inventory: &crate::Inventory, association: Option<&Path>) -> Option<String> {
    if let Some(id) = account_marker(inventory.snapshot()) {
        return Some(id.to_ascii_lowercase());
    }
    let association = read_association(association?)?;
    (association.hash.as_deref()? == inventory.snapshot_sha256()?).then_some(association.account_id)
}

fn helper_snapshot_account(inventory: &crate::Inventory) -> Option<String> {
    let snapshot = inventory.source_path()?;
    let association = snapshot.with_extension("profile.json");
    snapshot_account(inventory, Some(&association)).or_else(|| bound_account(snapshot, inventory))
}

fn inventory_account(app: &tauri::AppHandle, library: &crate::Library) -> Option<String> {
    if library.inventory_disabled { return None; }
    let marker = snapshot_account(&library.inventory, None);
    if marker.is_some() { return marker; }
    let helper = library.inventory_override.is_none()
        .then(|| helper_snapshot_account(&library.inventory)).flatten();
    helper.or_else(|| snapshot_account(&library.inventory, local_association_path(app).as_deref()))
}

#[tauri::command]
pub(crate) fn link_online_codex_to_inventory(
    app: tauri::AppHandle,
    inventory_revision: String,
) -> Result<(), String> {
    let state = app.state::<Mutex<crate::Library>>();
    let library = state.lock().map_err(|_| "Inventaire occupé.")?;
    if library.inventory_disabled
        || library.inventory.revision().as_deref() != Some(inventory_revision.as_str())
        || inventory_account(&app, &library).is_some()
    {
        return Err("L’inventaire a changé ou possède déjà un profil associé.".into());
    }
    let hash = library.inventory.snapshot_sha256().ok_or("Cet inventaire ne peut pas être associé.")?;
    let mut session = ONLINE_CODEX.lock().map_err(|_| "Codex occupé.")?;
    let (account, report) = session.last_success.as_ref().filter(|_| !session.bound)
        .ok_or("Consulte d’abord ton profil Warframe.")?;
    let association = local_association_path(&app).ok_or("Dossier d’association indisponible.")?;
    let cache = bound_report_path(&app).ok_or("Dossier de cache indisponible.")?;
    save_bound_report(&cache, account, report).map_err(|_| "Impossible d’enregistrer le relevé Codex.")?;
    write_json_atomically(&association, &json!({"accountId": account, "hash": hash}))
        .map_err(|_| "Impossible d’enregistrer l’association Codex.")?;
    session.bound = true;
    Ok(())
}

fn bound_report_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("codex-bound-scans.json"))
}

fn save_bound_report(path: &Path, account: &str, report: &Value) -> Result<(), String> {
    write_json_atomically(path, &json!({"accountId": account, "report": report}))
}

fn read_bound_report(path: &Path, account: &str) -> Option<Value> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT { return None; }
    let data: Value = serde_json::from_slice(&bytes).ok()?;
    if data["accountId"].as_str()? != account { return None; }
    let report = &data["report"];
    let now = std::time::UNIX_EPOCH.elapsed().ok()?.as_millis();
    let fetched_at = report["fetched_at"].as_u64().filter(|time| *time > 0 && u128::from(*time) <= now)?;
    let scans = report["scans"].as_array().filter(|scans| scans.len() <= 10_000)?;
    for row in scans {
        let pair = row.as_array().filter(|pair| pair.len() == 2)?;
        let id = pair[0].as_str()?;
        let base = id.strip_suffix(EXIMUS_SUFFIX).unwrap_or(id);
        let tail = base.strip_prefix("/Lotus/")?;
        if base.len() > 512 || tail.is_empty() || !tail.bytes().all(|byte|
            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'/' | b'-')
        ) || pair[1].as_u64().is_none_or(|count| count > 9_007_199_254_740_991) {
            return None;
        }
    }
    Some(json!({"fetched_at": fetched_at, "scans": scans}))
}

fn profile_scan_rows(profile: &Value) -> Option<&Value> {
    profile.pointer("/Stats/Scans").filter(|row| !row.is_null())
        .or_else(|| profile.pointer("/Results/0/Stats/Scans"))
}

static AYATAN_TREASURES: LazyLock<BTreeMap<String, &'static str>> = LazyLock::new(|| {
    CATALOG["extraInfo"].as_object().into_iter().flatten()
        .filter_map(|(id, _)| {
            let leaf = id.strip_prefix("/Lotus/Types/Items/FusionTreasures/")?;
            leaf.starts_with("OroFusex").then(|| (leaf.to_ascii_lowercase(), id.as_str()))
        })
        .collect()
});

fn ayatan_treasure(lowercase_id: &str) -> Option<&'static str> {
    let prop = lowercase_id.strip_prefix("/lotus/objects/gameplay/")?;
    AYATAN_TREASURES.get(prop.strip_suffix("deco").unwrap_or(prop)).copied()
}

struct ExtraEntry<'a> {
    primary: &'a str,
    members: Vec<&'a str>,
    factions: Vec<(&'a str, usize)>,
    eximus_scans: Option<u64>,
    image: Option<String>,
}

impl<'a> ExtraEntry<'a> {
    fn faction(&self) -> Option<&'a str> {
        // Keep the first faction in catalogue order when counts tie.
        self.factions.iter().rev().max_by_key(|(_, count)| *count).map(|(faction, _)| *faction)
    }
}

fn extra_entries(catalog: &Value) -> Vec<ExtraEntry<'_>> {
    let mut groups = BTreeMap::new();
    for (id, info) in catalog["extraInfo"].as_object().into_iter().flatten() {
        if catalog["requirements"].get(id).is_some() { continue; }
        let Some(name) = info["name"].as_str().filter(|name| !name.trim().is_empty()) else { continue };
        let group = groups.entry((name, info["scans"].as_u64())).or_insert_with(|| ExtraEntry {
            primary: id, members: Vec::new(), factions: Vec::new(), eximus_scans: None, image: None,
        });
        group.members.push(id);
        if let Some(faction) = info["faction"].as_str() {
            if let Some((_, count)) = group.factions.iter_mut().find(|(key, _)| *key == faction) {
                *count += 1;
            } else {
                group.factions.push((faction, 1));
            }
        }
        if group.eximus_scans.is_none() {
            group.eximus_scans = info["eximusScans"].as_u64().filter(|count| *count > 0);
        }
        if group.image.is_none() {
            group.image = info["icon"].as_str().and_then(codex_image);
        }
    }
    groups.into_values().collect()
}

pub(crate) fn codex_image(source: &str) -> Option<String> {
    const BASE: &str = "https://assets.wfhelper.com/";
    let (directory, filename) = source.strip_prefix(BASE)
        .and_then(|path| path.split_once('/')).unwrap_or(("enemies", source));
    if !matches!(directory, "enemies" | "icons") || filename.len() > 180
        || filename.starts_with('.') || !filename.ends_with(".png")
        || !filename.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'\'' | b'_' | b'-' | b'.')) {
        return None;
    }
    Some(format!("{BASE}{directory}/{}", filename.replace(' ', "%20").replace('\'', "%27")))
}

static EXTRA_ENTRIES: LazyLock<Vec<ExtraEntry<'static>>> = LazyLock::new(|| extra_entries(&CATALOG));

static EXTRA_VARIANTS: LazyLock<BTreeMap<String, &'static str>> = LazyLock::new(|| {
    EXTRA_ENTRIES.iter().flat_map(|group| {
        let primary = group.primary;
        group.members.iter().map(move |id| (id.to_ascii_lowercase(), primary))
    }).collect()
});

static EXTRA_EXIMUS: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| {
    EXTRA_ENTRIES.iter().filter(|group| group.eximus_scans.is_some())
        .map(|group| group.primary).collect()
});

fn extra_eximus_id(lowercase_id: &str) -> Option<String> {
    let stem = lowercase_id.strip_suffix("avatarleader")
        .or_else(|| lowercase_id.strip_suffix("leaderavatar"))?;
    let base = format!("{stem}avatar");
    let id = EXTRA_VARIANTS.get(&base)?;
    EXTRA_EXIMUS.contains(id).then(|| format!("{id}{EXIMUS_SUFFIX}"))
}

fn parse_profile(content: &str) -> Result<Value, String> {
    let profile: Value = serde_json::from_str(content.trim_start_matches('\u{feff}'))
        .map_err(|_| "Cet export ne contient pas de JSON lisible.")?;
    let (rows, count_key, fetched_at) = if let Some(rows) = profile_scan_rows(&profile) {
        (rows, "scans", None)
    } else {
        let account_valid = profile["accountId"].as_str().is_some_and(valid_account_id);
        if !account_valid {
            return Err("Choisis un export Stats.Scans ou le fichier codex-scans.json de WFHelper.".into());
        }
        let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_millis();
        let timestamp = profile["fetchedAt"].as_u64()
            .filter(|value| *value > 0 && u128::from(*value) <= now)
            .ok_or("La date de synchronisation du cache Codex est invalide.")?;
        (&profile["scans"], "count", Some(timestamp))
    };
    let mut result = parse_scan_rows(rows, count_key)?;
    if let Some(timestamp) = fetched_at {
        result["source"] = json!("wfhelper-cache");
        result["fetched_at"] = json!(timestamp);
    }
    Ok(result)
}

fn parse_scan_rows(rows: &Value, count_key: &str) -> Result<Value, String> {
    let rows = rows.as_array().filter(|rows| rows.len() <= 10_000)
        .ok_or("Cet export doit contenir une liste de 10 000 scans maximum.")?;
    let mut scans = BTreeMap::<String, u64>::new();
    for row in rows {
        let Some(id) = row["type"].as_str().filter(|id| {
            id.len() <= 512
                && id.strip_prefix("/Lotus/").is_some_and(|tail| {
                    !tail.is_empty()
                        && tail.bytes().all(|byte| {
                            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'/' | b'-')
                        })
                })
        }) else {
            continue;
        };
        let Some(count) = row[count_key]
            .as_u64()
            .filter(|count| *count <= 9_007_199_254_740_991)
        else {
            continue;
        };
        let lowercase_id = id.to_ascii_lowercase();
        let binding = &CATALOG["avatars"][&lowercase_id];
        let canonical_id = match binding["key"].as_str() {
            Some(key) => {
                let key = EXTRA_VARIANTS.get(&key.to_ascii_lowercase()).copied().unwrap_or(key);
                if binding["eximus"].as_bool() == Some(true) { format!("{key}{EXIMUS_SUFFIX}") }
                else { key.to_owned() }
            }
            None => extra_eximus_id(&lowercase_id).unwrap_or_else(|| {
                EXTRA_VARIANTS.get(&lowercase_id).copied()
                    .or_else(|| ayatan_treasure(&lowercase_id)).unwrap_or(id).to_owned()
            }),
        };
        let previous = scans.entry(canonical_id).or_default();
        *previous = (*previous).max(count);
    }
    if scans.is_empty() && !rows.is_empty() {
        return Err("Aucun relevé de scan valide dans cet export.".into());
    }
    Ok(json!({"scans": scans.into_iter().collect::<Vec<_>>()}))
}

// Never include these counters in the disk-backed Codex report or a different account.
pub(crate) fn personal_view(app: &tauri::AppHandle, library: &crate::Library, seen: Option<u64>) -> Value {
    let account = selected_account(app, library);
    let Ok(mut session) = ONLINE_CODEX.lock() else { return Value::Null };
    session.reconcile_binding(account.as_deref());
    let bound_report = session.last_success.as_ref().filter(|(id, _)|
        session.bound && Some(id) == account.as_ref() && session.personal.is_some()
    );
    let updated = bound_report.and_then(|(_, report)| report["fetched_at"].as_u64());
    json!({
        "available": account.is_some(),
        "retry": session.retry_after(Instant::now()).as_millis() as u64,
        "updated": updated,
        "payload": updated.filter(|_| updated != seen).and(session.personal.as_ref())
    })
}

fn load_online_scans(
    account_id: &str,
    fetch: impl FnOnce(&str) -> Result<Vec<u8>, String>,
) -> Result<(Value, Value), String> {
    if !valid_account_id(account_id) {
        return Err("L’identifiant du profil doit contenir 24 caractères hexadécimaux.".into());
    }
    let url = format!("https://api.warframe.com/cdn/getProfileViewingData.php?playerId={account_id}");
    let body = fetch(&url).map_err(|_| "Warframe n’a pas pu fournir ce profil.")?;
    let profile: Value = serde_json::from_slice(&body)
        .map_err(|_| "Warframe a renvoyé une réponse de profil illisible.")?;
    let rows = profile_scan_rows(&profile)
        .ok_or("Warframe n’a renvoyé aucun relevé du Codex pour ce profil.")?;
    let mut report = parse_scan_rows(rows, "scans")?;
    let timestamp = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as u64;
    report["fetched_at"] = json!(timestamp);
    Ok((report, crate::personal_loadouts::profile_fields(&profile)))
}

fn fetch_public_profile(url: &str) -> Result<Vec<u8>, String> {
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(20)))
        .tls_config(ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build())
        .build();
    let mut response = ureq::Agent::new_with_config(config).get(url)
        .header("Accept", "application/json")
        .header("User-Agent", concat!("WFHelper-Rust/", env!("CARGO_PKG_VERSION")))
        .call().map_err(|_| "Le profil Warframe est indisponible.")?;
    if response.status() != 200 {
        return Err("Le profil Warframe est indisponible.".into());
    }
    response.body_mut().with_config().limit(40_000_000).read_to_vec()
        .map_err(|_| "La réponse Warframe est incomplète ou trop volumineuse.".into())
}

#[tauri::command]
pub(crate) async fn refresh_online_codex(
    app: tauri::AppHandle,
    account_id: Option<String>,
    use_bound_account: Option<bool>,
) -> Result<Value, String> {
    let requested_binding = use_bound_account == Some(true);
    let (account_id, generation, bound) = {
        let state = app.state::<Mutex<crate::Library>>();
        let library = state.lock().map_err(|_| "Inventaire occupé.")?;
        let mut session = ONLINE_CODEX.lock().map_err(|_| "Codex occupé.")?;
        let active = selected_account(&app, &library);
        session.reconcile_binding(active.as_deref());
        let account_id = if requested_binding {
            Some(active.clone().ok_or("Aucun profil Codex disponible.")?)
        } else {
            account_id
        };
        let manual = account_id.is_some() && !requested_binding;
        let account_id = session.account_for_refresh(account_id)?;
        let bound = session.is_bound_refresh(&account_id, active.as_deref(), requested_binding, manual);
        if session.last_success.as_ref().is_some_and(|(id, _)| id != &account_id) {
            session.forget();
        }
        if !session.retry_after(Instant::now()).is_zero() {
            return session.finish(&account_id, Err("Attends une minute entre deux requêtes Codex.".into()));
        }
        session.last_attempt = Some(Instant::now());
        (account_id, session.generation, bound)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let result = load_online_scans(&account_id, fetch_public_profile);
        let state = app.state::<Mutex<crate::Library>>();
        let library = state.lock().map_err(|_| "Inventaire occupé.")?;
        let mut session = ONLINE_CODEX.lock().map_err(|_| "Codex occupé.")?;
        if bound && selected_account(&app, &library).as_deref() != Some(account_id.as_str()) {
            return Err("Le profil Codex a changé pendant la consultation.".into());
        }
        if session.generation != generation { return Err("Consultation Codex annulée.".into()); }
        let (result, personal) = match result {
            Ok((report, profile)) => (Ok(report), Some(profile)),
            Err(error) => (Err(error), None),
        };
        let succeeded = personal.is_some();
        let mut report = session.finish(&account_id, result);
        // finish invalidates data from a different account before we install the new profile.
        if succeeded {
            session.personal = personal;
            session.bound = bound;
        }
        if succeeded && bound {
            if let Ok(value) = &mut report {
                if bound_report_path(&app).is_none_or(|path| save_bound_report(&path, &account_id, value).is_err()) {
                    value["warning"] = json!("Le relevé n’a pas pu être enregistré pour le mode hors ligne.");
                }
            }
        }
        report
    })
        .await.map_err(|_| "Actualisation Codex interrompue.")?
}

#[tauri::command]
pub(crate) fn current_online_codex(app: tauri::AppHandle) -> Result<Value, String> {
    let state = app.state::<Mutex<crate::Library>>();
    let library = state.lock().map_err(|_| "Inventaire occupé.")?;
    let mut session = ONLINE_CODEX.lock().map_err(|_| "Codex occupé.")?;
    let saved = saved_profile(&app);
    let active = select_codex_account(saved.clone(), || inventory_account(&app, &library));
    let link_revision = (!library.inventory_disabled && library.inventory.snapshot_sha256().is_some() && active.is_none())
        .then(|| library.inventory.revision()).flatten();
    session.reconcile_binding(active.as_deref());
    if let (Some(account), Some(path)) = (&active, bound_report_path(&app)) {
        session.restore_bound_report(&path, account);
    }
    let mut view = session.view_at(Instant::now());
    view["bound_profile_available"] = json!(active.is_some());
    view["preferred_profile_saved"] = json!(saved.is_some());
    view["link_inventory_revision"] = json!(link_revision);
    Ok(view)
}


#[tauri::command]
pub(crate) fn forget_online_codex(app: tauri::AppHandle) -> Result<(), String> {
    let mut session = ONLINE_CODEX.lock().map_err(|_| "Codex occupé.")?;
    if session.bound {
        if let Some(path) = bound_report_path(&app) {
            match std::fs::remove_file(path) {
                Ok(()) => (),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return Err("Impossible d’effacer le relevé Codex hors ligne.".into()),
            }
        }
    }
    session.forget();
    Ok(())
}

#[tauri::command]
pub(crate) async fn choose_codex_profile(
    window: tauri::WebviewWindow,
) -> Result<Option<Value>, String> {
    follow::choose(
        window,
        &PROFILE,
        "Choisir l’export JSON des scans du Codex",
        parse_profile,
    )
    .await
}

#[tauri::command]
pub(crate) async fn poll_codex_profile(seen: Option<u32>) -> Result<Option<Value>, String> {
    follow::poll(&PROFILE, seen, parse_profile).await
}

#[tauri::command]
pub(crate) fn stop_codex_profile() -> Result<(), String> {
    follow::stop(&PROFILE)
}

static CATALOG: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/data/codexScanRequirements.json"))
        .expect("catalogue Codex enregistré dans le dépôt")
});

#[derive(Serialize)]
pub(super) struct Codex {
    rows: Vec<Entry>,
    reported: usize,
}

#[derive(Clone, Serialize)]
struct Entry {
    id: String,
    name: String,
    faction: Option<String>,
    required: Option<u64>,
    scans: Option<u64>,
    image: Option<String>,
    planets: Vec<String>,
    wiki_page: Option<String>,
}

pub(super) fn project(snapshot: Option<&Value>) -> Codex {
    build(&CATALOG, snapshot)
}

#[derive(Serialize)]
pub(super) struct Detail<'a> {
    id: String,
    class: Option<&'a str>,
    description: Option<&'a str>,
    base_level: Option<u64>,
    tiles: Vec<&'a str>,
    missions: Vec<&'a str>,
    wiki_page: Option<&'a str>,
}

pub(super) fn entry_detail(id: &str) -> Option<Detail<'static>> {
    detail(&CATALOG, id)
}

fn detail<'a>(catalog: &'a Value, id: &str) -> Option<Detail<'a>> {
    let base_id = id.strip_suffix(EXIMUS_SUFFIX).unwrap_or(id);
    let entry = catalog["requirements"].get(base_id).or_else(|| catalog["extraInfo"].get(base_id))?;
    if id != base_id && entry["eximusScans"].as_u64().filter(|count| *count > 0).is_none() {
        return None;
    }
    let text = |key| entry[key].as_str().map(str::trim).filter(|text| !text.is_empty());
    let strings = |key| entry[key].as_array().into_iter().flatten().filter_map(Value::as_str)
        .map(str::trim).filter(|text| !text.is_empty()).collect();
    Some(Detail {
        id: id.into(),
        class: text("type"),
        description: text("description"),
        base_level: entry["baseLevel"].as_u64().filter(|level| *level > 0),
        tiles: strings("tileSets"),
        missions: strings("missions"),
        wiki_page: text("link"),
    })
}

fn build(catalog: &Value, snapshot: Option<&Value>) -> Codex {
    let mut counts = BTreeMap::<&str, u64>::new();
    for row in snapshot
        .and_then(|data| data["LoreFragmentScans"].as_array())
        .into_iter()
        .flatten()
    {
        let Some(id) = row["ItemType"]
            .as_str()
            .filter(|id| id.starts_with("/Lotus/") && id.len() <= 512)
        else {
            continue;
        };
        let Some(count) = row["Progress"]
            .as_u64()
            .filter(|count| *count <= 9_007_199_254_740_991)
        else {
            continue;
        };
        let previous = counts.entry(id).or_default();
        *previous = (*previous).max(count);
    }
    let mut entries = BTreeMap::new();
    let extra: BTreeMap<_, _> = extra_entries(catalog).into_iter().map(|group| (group.primary, group)).collect();
    for section in ["extraInfo", "requirements"] {
        for (id, info) in catalog[section].as_object().into_iter().flatten() {
            let group = (section == "extraInfo").then(|| extra.get(id.as_str())).flatten();
            if section == "extraInfo" && group.is_none() { continue; }
            let Some(name) = info["name"].as_str().filter(|name| !name.trim().is_empty()) else {
                continue;
            };
            let faction = group.and_then(ExtraEntry::faction).or_else(|| info["faction"].as_str());
            let extra_wildlife = group.is_some() && faction == Some("wildlife");
            let scans = (faction == Some("lore"))
                .then(|| {
                    counts
                        .get(id.as_str())
                        .into_iter()
                        .chain(counts.get(format!("{id}Deco").as_str()))
                        .max()
                        .copied()
                })
                .flatten();
            let entry = Entry {
                id: id.clone(),
                name: name.into(),
                faction: faction.map(str::to_owned),
                required: info["scans"].as_u64().filter(|required| *required > 0)
                    .or(extra_wildlife.then_some(WILDLIFE_REQUIRED_SCANS)),
                scans,
                image: group.and_then(|group| group.image.clone())
                    .or_else(|| info["image"].as_str().and_then(codex_image)),
                planets: info["planets"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|row| row.as_str().map(str::to_owned))
                    .collect(),
                wiki_page: info["link"]
                    .as_str()
                    .filter(|link| !link.is_empty())
                    .map(str::to_owned),
            };
            let eximus_scans = group.and_then(|group| group.eximus_scans)
                .or_else(|| info["eximusScans"].as_u64().filter(|count| *count > 0));
            if let Some(required) = eximus_scans {
                let id = format!("{id}{EXIMUS_SUFFIX}");
                entries.insert(
                    id.clone(),
                    Entry {
                        id,
                        name: format!("{} Eximus", entry.name),
                        required: Some(required),
                        scans: None,
                        ..entry.clone()
                    },
                );
            }
            entries.insert(id.clone(), entry);
        }
    }
    let rows: Vec<_> = entries.into_values().collect();
    let reported = rows.iter().filter(|row| row.scans.is_some()).count();
    Codex { rows, reported }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn current_codex_session_recovers_scans_and_delay_without_exposing_profile_id() {
        let account = "0123456789abcdef01234567";
        let now = Instant::now();
        let mut session = OnlineCodexSession::default();
        session.last_attempt = Some(now);
        let report = json!({"scans":[["/Lotus/Enemy",9]],"fetched_at":1_710_000_000_123_u64});
        session.finish(account, Ok(report.clone())).unwrap();
        let state = session.view_at(now + Duration::from_secs(15));
        assert_eq!(state["report"], report);
        assert_eq!(state["retry_after_ms"], 45_000);
        assert!(!state.to_string().contains(account));
        session.forget();
        assert!(session.view_at(now)["report"].is_null());
        assert_eq!(session.view_at(now + Duration::from_secs(61))["retry_after_ms"], 0);
    }

    #[test]
    fn codex_failed_refresh_preserves_only_the_same_profiles_last_success() {
        let account = "0123456789abcdef01234567";
        let other = "1123456789abcdef01234567";
        let mut session = OnlineCodexSession::default();
        let current = json!({"scans":[["/Lotus/Enemy",9]],"fetched_at":1_710_000_000_123_u64});
        assert_eq!(session.finish(account, Ok(current.clone())).unwrap(), current);
        let stale = session.finish(account, Err("Warframe indisponible".into())).unwrap();
        assert_eq!(stale["scans"], current["scans"]);
        assert_eq!(stale["fetched_at"], current["fetched_at"]);
        assert_eq!(stale["warning"], "Warframe indisponible");
        assert!(!stale.to_string().contains(account));
        assert!(session.finish(other, Err("Profil indisponible".into())).is_err());
        assert!(session.finish(account, Err("Profil indisponible".into())).is_err());
        session.finish(account, Ok(current)).unwrap();
        session.forget();
        assert!(session.finish(account, Err("Profil indisponible".into())).is_err());
    }

    #[test]
    fn codex_images_use_allowlisted_catalogue_paths_and_survive_grouping() {
        let report = build(&json!({"requirements": {
            "/Lotus/TestAlpha": {"name":"Alpha", "image":"Alpha.png", "eximusScans":3},
            "/Lotus/TestUnsafe": {"name":"Unsafe", "image":"../Alpha.png"}
        }, "extraInfo": {
            "/Lotus/TestBetaA": {"name":"Beta", "icon":"https://assets.wfhelper.com.evil.example/icons/Bad.png"},
            "/Lotus/TestBetaB": {"name":"Beta", "icon":"https://assets.wfhelper.com/icons/Good.png"}
        }}), None);
        let rows = serde_json::to_value(report).unwrap();
        let portrait = |name| rows["rows"].as_array().unwrap().iter()
            .find(|row| row["name"] == name).unwrap()["image"].as_str();
        assert_eq!(portrait("Alpha"), Some("https://assets.wfhelper.com/enemies/Alpha.png"));
        assert_eq!(portrait("Alpha Eximus"), portrait("Alpha"));
        assert_eq!(portrait("Beta"), Some("https://assets.wfhelper.com/icons/Good.png"));
        assert_eq!(portrait("Unsafe"), None);
    }

    #[test]
    fn grouped_eximus_variants_use_their_own_scan_counter() {
        let report = parse_profile(r#"{"Stats":{"Scans":[
            {"type":"/Lotus/Types/Enemies/Corpus/Narmer/Avatars/PNWNarmerMeleeSpacemanAvatar","scans":11},
            {"type":"/Lotus/Types/Enemies/Corpus/Narmer/Avatars/PNWNarmerMeleeSpacemanAvatarLeader","scans":2},
            {"type":"/Lotus/Types/Enemies/Corpus/Narmer/Avatars/PNWNarmerMeleeSpacemanLeaderAvatar","scans":3}
        ]}}"#).unwrap();
        let rows = project(None).rows;
        let base = rows.iter().find(|row| row.name == "Narmer Prod Crewman").unwrap();
        let leader = rows.iter().find(|row| row.name == "Narmer Prod Crewman Eximus").unwrap();
        assert_eq!(leader.required, Some(3));
        assert_eq!(report["scans"], json!([[base.id, 11], [leader.id, 3]]));
    }

    #[test]
    fn codex_groups_extra_enemies_across_factions_without_folding_distinct_requirements() {
        let report = parse_profile(r#"{"Stats":{"Scans":[
            {"type":"/Lotus/Types/Enemies/NewWar/Archons/ArchonBorealAvatarPNW","scans":1}
        ]}}"#).unwrap();
        let rows = project(None).rows;
        let boreal: Vec<_> = rows.iter().filter(|row| row.name == "Archon Boreal").collect();
        assert_eq!(boreal.len(), 1);
        assert_eq!(boreal[0].faction.as_deref(), Some("sentient"));
        assert_eq!(report["scans"], json!([[boreal[0].id, 1]]));
        let trooper: Vec<_> = rows.iter().filter(|row| row.name == "Narmer Trooper").collect();
        assert_eq!(trooper.len(), 2);
        assert!(trooper.iter().any(|row| row.required.is_none()));
        assert!(trooper.iter().any(|row| row.required == Some(20)));
    }

    #[test]
    fn conservation_variants_share_one_entry_and_the_upstream_scan_threshold() {
        let report = parse_profile(r#"{"Stats":{"Scans":[
            {"type":"/Lotus/Types/NeutralCreatures/Conservation/BirdOfPrey/CommonFemaleBirdOfPreyAvatar","scans":11},
            {"type":"/Lotus/Types/NeutralCreatures/Conservation/BirdOfPrey/CommonMaleBirdOfPreyAvatar","scans":20}
        ]}}"#).unwrap();
        let rows = project(None).rows;
        let condrocs: Vec<_> = rows.iter().filter(|row| row.name == "Common Condroc").collect();
        assert_eq!(condrocs.len(), 1);
        assert_eq!(condrocs[0].required, Some(20));
        assert_eq!(condrocs[0].scans, None);
        assert_eq!(report["scans"], json!([[condrocs[0].id, 20]]));
        assert!(rows.iter().any(|row| row.name == "Emperor Condroc" && row.id != condrocs[0].id));
    }

    #[test]
    fn ayatan_props_credit_catalogue_entries_without_double_counting() {
        let report = parse_profile(r#"{"Stats":{"Scans":[
            {"type":"/Lotus/Objects/Gameplay/OroFusexOrnamentADeco","scans":7},
            {"type":"/Lotus/Types/Items/FusionTreasures/OroFusexOrnamentA","scans":4},
            {"type":"/Lotus/Objects/Gameplay/OroFusexADeco","scans":2},
            {"type":"/Lotus/Objects/Gameplay/OroFusexOrnamentZDeco","scans":1}
        ]}}"#).unwrap();
        assert_eq!(report["scans"], json!([
            ["/Lotus/Objects/Gameplay/OroFusexOrnamentZDeco", 1],
            ["/Lotus/Types/Items/FusionTreasures/OroFusexA", 2],
            ["/Lotus/Types/Items/FusionTreasures/OroFusexOrnamentA", 7]
        ]));
    }


    #[test]
    fn legacy_codex_profile_requires_the_same_account_and_exact_inventory_bytes() {
        let root = tempfile::tempdir().unwrap();
        let snapshot = root.path().join("api-helper").join("inventory.json");
        std::fs::create_dir(snapshot.parent().unwrap()).unwrap();
        let original = br#"{"MiscItems":[]}"#;
        std::fs::write(&snapshot, original).unwrap();
        let accepted = crate::Inventory::load(&snapshot, None).unwrap().unwrap();
        let account = "0123456789abcdef01234567";
        std::fs::write(root.path().join("codex-profile.json"), json!({"accountId":account}).to_string()).unwrap();
        let binding = root.path().join("inventory-profile-binding.json");
        let hash = "a8d48fb39e2016cddf8ede466dde8d2ce795433f8d966e10f23669a49567bc7a";
        std::fs::write(&binding, json!({"accountId":account,"hash":hash}).to_string()).unwrap();
        assert_eq!(bound_account(&snapshot, &accepted).as_deref(), Some(account));
        std::fs::write(&snapshot, br#"{"MiscItems": []}"#).unwrap();
        let replacement = crate::Inventory::load(&snapshot, None).unwrap().unwrap();
        assert_eq!(bound_account(&snapshot, &replacement), None);
        std::fs::write(&binding, json!({"accountId":"abcdef0123456789abcdef01","hash":hash}).to_string()).unwrap();
        assert_eq!(bound_account(&snapshot, &accepted), None);
        assert_eq!(bound_account(&snapshot, &crate::Inventory::default()), None);
    }

    #[test]
    fn typing_the_associated_account_preserves_the_inventory_binding() {
        let account = "0123456789abcdef01234567";
        let other = "abcdef0123456789abcdef01";
        let mut session = OnlineCodexSession::default();
        assert!(session.is_bound_refresh(account, Some(account), false, true));
        assert!(!session.is_bound_refresh(other, Some(account), false, true));
        assert!(!session.is_bound_refresh(account, None, false, true));
        assert!(!session.is_bound_refresh(account, Some(account), false, false));
        session.bound = true;
        assert!(session.is_bound_refresh(account, Some(account), false, false));
    }

    #[test]
    fn saved_profile_overrides_inventory_and_replacing_it_discards_old_scans() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("codex-preferred-profile.json");
        let first = "0123456789abcdef01234567";
        let other = "abcdef0123456789abcdef01";
        let mut session = OnlineCodexSession::default();
        session.set_preferred_profile(&path, Some(first.to_uppercase())).unwrap();
        assert_eq!(preferred_profile(&path).as_deref(), Some(first));
        assert_eq!(select_codex_account(preferred_profile(&path), || Some(other.to_owned())).as_deref(), Some(first));
        assert_eq!(select_codex_account(preferred_profile(&path), || None).as_deref(), Some(first));
        session.finish(first, Ok(json!({"scans": []}))).unwrap();
        assert!(session.set_preferred_profile(&path, Some("bad".to_owned())).is_err());
        assert_eq!(preferred_profile(&path).as_deref(), Some(first));
        assert!(session.account_for_refresh(None).is_ok());
        session.set_preferred_profile(&path, Some(other.to_owned())).unwrap();
        assert_eq!(preferred_profile(&path).as_deref(), Some(other));
        assert!(session.account_for_refresh(None).is_err());
        session.set_preferred_profile(&path, None).unwrap();
        assert_eq!(select_codex_account(preferred_profile(&path), || Some(first.to_owned())).as_deref(), Some(first));
    }

    #[test]
    fn helper_can_provide_the_account_and_hash_in_one_snapshot_sidecar() {
        let root = tempfile::tempdir().unwrap();
        let snapshot = root.path().join("inventory.json");
        let sidecar = root.path().join("inventory.profile.json");
        let first = "0123456789abcdef01234567";
        let other = "abcdef0123456789abcdef01";
        std::fs::write(&snapshot, br#"{"MiscItems":[],"RegularCredits":100}"#).unwrap();
        let old = crate::Inventory::load(&snapshot, None).unwrap().unwrap();
        write_json_atomically(&sidecar, &json!({
            "accountId": first, "hash": old.snapshot_sha256()
        })).unwrap();
        assert_eq!(helper_snapshot_account(&old).as_deref(), Some(first));
        let incomplete = root.path().join("other-inventory.json");
        std::fs::write(&incomplete, br#"{"MiscItems":["#).unwrap();
        assert!(crate::Inventory::load(&incomplete, None).is_err());
        assert_eq!(helper_snapshot_account(&old).as_deref(), Some(first));
        std::fs::write(&snapshot, br#"{"MiscItems":[],"RegularCredits":101}"#).unwrap();
        let new = crate::Inventory::load(&snapshot, None).unwrap().unwrap();
        assert_eq!(helper_snapshot_account(&new), None);
        write_json_atomically(&sidecar, &json!({
            "accountId": other, "hash": new.snapshot_sha256()
        })).unwrap();
        assert_eq!(helper_snapshot_account(&new).as_deref(), Some(other));
        assert_eq!(helper_snapshot_account(&old), None);
    }

    #[test]
    fn helper_binding_keeps_codex_across_refreshes_and_discards_it_on_account_switch() {
        let root = tempfile::tempdir().unwrap();
        let snapshot = root.path().join("api-helper").join("inventory.json");
        std::fs::create_dir(snapshot.parent().unwrap()).unwrap();
        let profile = root.path().join("codex-profile.json");
        let binding = root.path().join("inventory-profile-binding.json");
        let accept = |raw: &[u8], account| {
            std::fs::write(&snapshot, raw).unwrap();
            let inventory = crate::Inventory::load(&snapshot, None).unwrap().unwrap();
            write_json_atomically(&profile, &json!({"accountId": account})).unwrap();
            write_json_atomically(&binding, &json!({
                "accountId": account, "hash": inventory.snapshot_sha256()
            })).unwrap();
            inventory
        };
        let first = "0123456789abcdef01234567";
        let other = "abcdef0123456789abcdef01";
        let before = accept(br#"{"MiscItems":[],"RegularCredits":100}"#, first);
        let report = json!({"fetched_at": 1_710_000_000_123_u64, "scans": [["/Lotus/Enemy", 7]]});
        let mut session = OnlineCodexSession::default();
        let id = bound_account(&snapshot, &before).unwrap();
        session.finish(&id, Ok(report.clone())).unwrap();
        session.bound = true;

        let updated = accept(br#"{"MiscItems":[],"RegularCredits":101}"#, first);
        let active = bound_account(&snapshot, &updated);
        session.reconcile_binding(active.as_deref());
        assert_eq!(session.view_at(Instant::now())["report"], report);

        let switched = accept(br#"{"MiscItems":[],"RegularCredits":20}"#, other);
        assert!(bound_account(&snapshot, &updated).is_none());
        let active = bound_account(&snapshot, &switched);
        session.reconcile_binding(active.as_deref());
        assert_eq!(active.as_deref(), Some(other));
        assert!(session.view_at(Instant::now())["report"].is_null());
    }

    #[test]
    fn a_fresh_inventory_uses_its_own_account_marker_or_the_exact_user_link() {
        let directory = tempfile::tempdir().unwrap();
        let snapshot = directory.path().join("auto.json");
        let association = directory.path().join("association.json");
        let account = "0123456789abcdef01234567";
        let other = "abcdef0123456789abcdef01";
        std::fs::write(&snapshot, json!({"MiscItems":[],"AccountID":{"$oid":account.to_uppercase()}}).to_string()).unwrap();
        let marked = crate::Inventory::load(&snapshot, None).unwrap().unwrap();
        assert_eq!(snapshot_account(&marked, Some(&association)).as_deref(), Some(account));
        std::fs::write(&snapshot, br#"{"MiscItems":[]}"#).unwrap();
        let unmarked = crate::Inventory::load(&snapshot, None).unwrap().unwrap();
        let hash = unmarked.snapshot_sha256().unwrap();
        assert_eq!(snapshot_account(&unmarked, Some(&association)), None);
        write_json_atomically(&association, &json!({"accountId":other, "hash":hash})).unwrap();
        assert_eq!(snapshot_account(&unmarked, Some(&association)).as_deref(), Some(other));
        assert_eq!(snapshot_account(&marked, Some(&association)).as_deref(), Some(account));
        std::fs::write(&snapshot, br#"{"MiscItems": []}"#).unwrap();
        let changed = crate::Inventory::load(&snapshot, None).unwrap().unwrap();
        assert_eq!(snapshot_account(&changed, Some(&association)), None);
    }

    #[test]
    fn restores_only_the_matching_bound_codex_report_and_rejects_an_invalid_cache() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("codex.json");
        let account = "0123456789abcdef01234567";
        let other = "abcdef0123456789abcdef01";
        let report = json!({"fetched_at": 1_710_000_000_123_u64, "scans": [["/Lotus/Enemy#leader", 7]]});
        save_bound_report(&path, account, &report).unwrap();
        assert_eq!(read_bound_report(&path, account), Some(report));
        let mut restarted = OnlineCodexSession::default();
        restarted.restore_bound_report(&path, account);
        assert_eq!(restarted.view_at(Instant::now())["report"]["cached"], true);
        assert_eq!(restarted.account_for_refresh(None).unwrap(), account);
        restarted.reconcile_binding(Some(other));
        assert!(restarted.view_at(Instant::now())["report"].is_null());
        assert_eq!(read_bound_report(&path, other), None);
        let invalid = json!({"fetched_at": 1_710_000_000_123_u64, "scans": [["/Lotus/Enemy", -1]]});
        save_bound_report(&path, account, &invalid).unwrap();
        assert_eq!(read_bound_report(&path, account), None);
        std::fs::write(&path, b"{").unwrap();
        assert_eq!(read_bound_report(&path, account), None);
    }

    #[test]
    fn changing_inventory_account_clears_only_the_linked_online_codex_report() {
        let first = "0123456789abcdef01234567";
        let other = "abcdef0123456789abcdef01";
        let mut session = OnlineCodexSession::default();
        session.finish(first, Ok(json!({"scans": []}))).unwrap();
        session.reconcile_binding(Some(other));
        assert!(session.account_for_refresh(None).is_ok());

        session.bound = true;
        session.personal = Some(json!({"Stats": {"Income": 42}}));
        session.reconcile_binding(Some(first));
        assert!(session.account_for_refresh(None).is_ok());
        assert!(session.personal.is_some());
        session.reconcile_binding(Some(other));
        assert!(session.account_for_refresh(None).is_err());
        assert!(session.personal.is_none());
        assert_eq!(session.generation, 1);
    }
    #[test]
    fn refreshing_the_current_codex_requires_a_successful_profile_and_respects_forget() {
        let mut session = OnlineCodexSession::default();
        let account = "0123456789abcdef01234567";
        assert!(session.account_for_refresh(None).is_err());
        assert_eq!(session.account_for_refresh(Some(account.into())).unwrap(), account);
        assert!(session.account_for_refresh(None).is_err());
        session.finish(account, Ok(json!({"scans": []}))).unwrap();
        assert_eq!(session.account_for_refresh(None).unwrap(), account);
        session.forget();
        assert!(session.account_for_refresh(None).is_err());
    }

    #[test]
    fn online_codex_uses_public_profile_contract_only_and_redacts_failures() {
        let id = "0123456789abcdef01234567";
        let payload = br#"{"Results":[{"Stats":{"Scans":[{"type":"/Lotus/TestAvatar","scans":8}]}}],"accountId":"0123456789abcdef01234567"}"#;
        let (parsed, _) = load_online_scans(id, |url| {
            assert!(url.ends_with("?playerId=0123456789abcdef01234567"));
            Ok(payload.to_vec())
        }).unwrap();
        assert_eq!(parsed["scans"], json!([["/Lotus/TestAvatar",8]]));
        assert!(!parsed.to_string().contains(id));
        assert!(load_online_scans("evil?account=2", |_| panic!("unexpected fetch")).is_err());
        let failure = load_online_scans(id, |url| Err(url.to_owned())).unwrap_err();
        assert!(!failure.contains(id));
        assert!(load_online_scans(id, |_| Ok(br#"{"scans":[]}"#.to_vec())).is_err());
        assert!(load_online_scans(id, |_| Ok(b"Could not find requested account".to_vec())).is_err());
    }

    #[test]
    fn imports_the_upstream_scan_cache_with_its_real_timestamp_and_no_account_id() {
        let cached = json!({
            "accountId":"0123456789abcdef01234567","fetchedAt":1710000000123_i64,
            "scans":[{"type":"/Lotus/TestAvatar","count":9},{"type":"/Lotus/ZeroAvatar","count":0}]
        });
        let parsed = parse_profile(&cached.to_string()).unwrap();
        assert_eq!(parsed["scans"], json!([["/Lotus/TestAvatar",9],["/Lotus/ZeroAvatar",0]]));
        assert_eq!(parsed["fetched_at"], 1710000000123_i64);
        assert_eq!(parsed["source"], "wfhelper-cache");
        assert!(!parsed.to_string().contains("0123456789abcdef"));
        let unrelated = r#"{"scans":[],"fetchedAt":10}"#;
        assert!(parse_profile(unrelated).is_err());
        assert!(parse_profile(r#"{"accountId":"0123456789abcdef01234567","scans":[],"fetchedAt":99999999999999}"#).is_err());
    }

    #[test]
    fn detail_uses_exact_codex_id_for_same_name_variants() {
        let data = json!({
            "requirements":{
                "/Lotus/Enemy/A":{"name":"Crewman","baseLevel":5,"type":"Ranged","description":"A description","tileSets":["Ship"],"missions":["Defense"]},
                "/Lotus/Enemy/B":{"name":"Crewman","baseLevel":20,"link":"Crewman Eximus"}
            }
        });
        let first = detail(&data, "/Lotus/Enemy/A").unwrap();
        let second = detail(&data, "/Lotus/Enemy/B").unwrap();
        assert_eq!(first.base_level, Some(5));
        assert_eq!(first.class, Some("Ranged"));
        assert_eq!(first.description, Some("A description"));
        assert_eq!(first.tiles, ["Ship"]);
        assert_eq!(first.missions, ["Defense"]);
        assert_eq!(second.base_level, Some(20));
        assert_eq!(second.wiki_page, Some("Crewman Eximus"));
        assert!(detail(&data, "Crewman").is_none());
    }

    #[test]
    fn followed_profile_preserves_last_good_scans_during_rewrites_without_leaking_other_fields() {
        let profile = |count| {
            json!({"Results":[{"Stats":{"Scans":[
            {"type":"/Lotus/TestAvatar","scans":count},{"type":"/Lotus/TestAvatar","scans":1},
            {"type":"/Lotus/Invalid","scans":"70"},{"type":"https://outside.test","scans":8}
        ]}}],"unused":{"private":"must not project"}})
        };
        let (initial, change) = (profile(3), profile(24));
        let path = std::env::temp_dir().join(format!(
            "wfhelper-codex-{}-{}.json",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        std::fs::write(&path, initial.to_string()).unwrap();
        let mut source =
            crate::history_view::follow::Source::open(path.clone(), 1, parse_profile).unwrap();
        let first = source.report(None, None);
        assert_eq!(
            first["snapshot"]["scans"],
            json!([["/Lotus/TestAvatar", 3]])
        );
        assert!(!first.to_string().contains("must not project"));
        std::fs::write(&path, "{").unwrap();
        assert!(source.refresh(parse_profile).is_err());
        assert_eq!(source.snapshot["scans"], first["snapshot"]["scans"]);
        std::fs::write(&path, change.to_string()).unwrap();
        assert!(source.refresh(parse_profile).unwrap());
        assert_eq!(source.snapshot["scans"], json!([["/Lotus/TestAvatar", 24]]));
        std::fs::remove_file(path).unwrap();
        assert_eq!(
            parse_profile(r#"{"Stats":{"Scans":[]}}"#).unwrap(),
            json!({"scans":[]})
        );
        assert!(parse_profile(r#"{"Stats":{"Scans":[{"type":"bad","scans":0}]}}"#).is_err());
    }

    #[test]
    fn profile_import_credits_exact_avatar_bindings_separately_from_the_eximus() {
        let report = parse_profile(r#"{"Stats":{"Scans":[
            {"type":"/Lotus/Types/Enemies/Infested/AiWeek/Crawlers/CrawlerAvatar","scans":35},
            {"type":"/Lotus/Types/Enemies/Infested/AiWeek/Crawlers/CrawlerAvatarLeader","scans":3},
            {"type":"/Lotus/Types/Enemies/Infested/AiWeek/Crawlers/1999RunnerCrawlerAvatar","scans":20}
        ]}}"#).unwrap();
        let base = "/Lotus/Types/Enemies/Infested/AiWeek/Crawlers/MeleeCrawler";
        assert_eq!(report["scans"], json!([[base, 35], [format!("{base}#leader"), 3]]));
    }

    #[test]
    fn catalog_lists_eximus_with_its_own_requirement_and_base_detail() {
        let data = project(None);
        let base = data.rows.iter().find(|row| row.name == "Arid Butcher").unwrap();
        let leader = data.rows.iter().find(|row| row.name == "Arid Butcher Eximus").unwrap();
        assert_eq!(base.required, Some(20));
        assert_eq!(leader.required, Some(3));
        assert_eq!(leader.scans, None);
        assert_eq!(leader.id, format!("{}#leader", base.id));
        let base_detail = entry_detail(&base.id).unwrap();
        let leader_detail = entry_detail(&leader.id).unwrap();
        assert_eq!(leader_detail.id, leader.id);
        assert_eq!(leader_detail.description, base_detail.description);
        assert_eq!(leader_detail.wiki_page, Some("Butcher#Arid"));
        assert_eq!(leader.wiki_page.as_deref(), leader_detail.wiki_page);
    }

    #[test]
    fn fragments_use_local_counts_and_enemies_keep_unknown_progress() {
        let catalogue = json!({"extraInfo":{
            "/Lotus/Fragment":{"name":"Fragment","faction":"lore","scans":5},
            "/Lotus/Unknown":{"name":"Other fragment","faction":"lore","scans":5}
        },"requirements":{"/Lotus/Enemy":{"name":"Enemy","faction":"grineer","scans":20}}});
        let snapshot = json!({"LoreFragmentScans":[
            {"ItemType":"/Lotus/FragmentDeco","Progress":3},
            {"ItemType":"/Lotus/FragmentDeco","Progress":2},
            {"ItemType":"/Lotus/Enemy","Progress":20},
            {"ItemType":"/Lotus/Unknown","Progress":"0"}
        ]});
        let data = build(&catalogue, Some(&snapshot));
        assert_eq!(data.reported, 1);
        assert_eq!(data.rows[0].scans, None);
        assert_eq!(data.rows[1].scans, Some(3));
        assert_eq!(data.rows[2].scans, None);
        assert!(project(None).rows.len() > 1000);
    }
}
