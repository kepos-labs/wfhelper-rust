#![windows_subsystem = "windows"]

mod catalog;
mod icon_decode;
mod market_view;
use wfhelper_rust::overlay;
mod public_data;
mod theme;

use std::{
    cell::RefCell,
    collections::VecDeque,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{BufWriter, Read, Write},
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use theme::{FontRole, Ink, Surface};
use wfhelper_rust::{
    drops, foundry, goal_file, incarnon, mastery, recipes, relics, riven_grade, syndicates, world, Inventory,
};
use windows_sys::Win32::{
    Foundation::{FILETIME, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        AlphaBlend, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetStockObject,
        InvalidateRect, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BI_RGB, BLENDFUNCTION,
        COLOR_WINDOW, DEFAULT_GUI_FONT, DIB_RGB_COLORS, HFONT,
    },
    System::{LibraryLoader::GetModuleHandleW, Time::FileTimeToSystemTime},
    UI::{
        Controls::{Dialogs::*, DRAWITEMSTRUCT},
        Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_T},
        WindowsAndMessaging::*,
    },
};

const OPEN: i32 = 1;
const QUERY: i32 = 2;
const LIST: i32 = 3;
const SOURCE: i32 = 4;
const STATUS: i32 = 5;
const CATALOG: i32 = 7;
const HEADING: i32 = 8;
const BRAND: i32 = 9;
const NAV: i32 = 20;
const CATEGORY: i32 = 10;
const SORT: i32 = 11;
const ADD_GOAL: i32 = 12;
const REMOVE_GOAL: i32 = 13;
const EXPORT: i32 = 14;
const HISTORY: i32 = 15;
const HISTORY_INFO: i32 = 16;
const UPDATE_WORLD: i32 = 17;
const COL_ONE: i32 = 50;
const COLLECTION: i32 = 40;
const ROADMAP: i32 = 41;
const INCARNONS: i32 = 42;
const ITEM_CATALOG: i32 = 43;
const DETAIL_TITLE: i32 = 44;
const DETAIL_LINE: i32 = 45;
const DETAIL_IMAGE: i32 = 46;
const SHOW_ICON: i32 = 47;
const CARD_TOGGLE: i32 = 54;
const CARD_PREV: i32 = 55;
const CARD_NEXT: i32 = 56;
const CARD_PAGE: i32 = 57;
const DETAILS: i32 = 58;
const CARD_ICONS: i32 = 59;
const CARD_FIRST: i32 = 60;
const MARKET_SEARCH: i32 = 77;
const MARKET_ITEM: i32 = 78;
const MARKET_OFFERS: i32 = 79;
const MARKET_RANK: i32 = 80;
const MARKET_SUBTYPE: i32 = 81;
const PREVIEW_OVERLAY: i32 = 82;
const ENABLE_OVERLAY_HOTKEY: i32 = 83;
const OVERLAY_HOTKEY: i32 = 84;
const RELIC_REWARDS: i32 = 85;
const RELIC_LOAD: i32 = 86;
const RELIC_ERA: i32 = 87;
const RELIC_SQUAD: i32 = 88;
const POLL_RELICS: usize = 8;
const FOUNDRY_TABS: [(i32, View, &str); 4] = [
    (70, View::Foundry, "En cours"),
    (71, View::Recipes, "Recettes"),
    (72, View::Goals, "Objectifs"),
    (73, View::Shopping, "À récolter"),
];
const WIKI_TABS: [(i32, drops::SearchMode, &str); 3] = [
    (74, drops::SearchMode::Item, "Par objet"),
    (75, drops::SearchMode::Place, "Par lieu"),
    (76, drops::SearchMode::Enemy, "Par ennemi"),
];
const PAGE_SIZE: usize = 6;
const POLL_ICON: usize = 5;

struct IconJob {
    item: String,
    result: Receiver<IconReply>,
    announce: bool,
}
const INVENTORY_FILTERS: [(&str, &[&str]); 7] = [
    ("Tout le stock", &[]),
    ("Équipement", &["Suits", "LongGuns", "Pistols", "Melee"]),
    ("Compagnons", &["Sentinels"]),
    ("Mods", &["Upgrades", "RawUpgrades"]),
    ("Schémas", &["Recipes"]),
    ("Objets divers", &["MiscItems"]),
    ("Consommables", &["Consumables"]),
];
const SORTS: [&str; 3] = ["Nom (A → Z)", "Quantité décroissante", "Catégorie"];
const POLL_FILE: usize = 1;
const POLL_IMPORT: usize = 2;
const POLL_WORLD: usize = 3;
const POLL_WIKI: usize = 4;
const POLL_MARKET: usize = 6;
const POLL_OVERLAY: usize = 7;

struct Import {
    path: PathBuf,
    result: Receiver<Result<Option<Inventory>, String>>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum View {
    #[default]
    Dashboard,
    Inventory,
    Relics,
    Foundry,
    Recipes,
    Goals,
    Shopping,
    Rivens,
    Mastery,
    Incarnon,
    Roadmap,
    Stats,
    Trades,
    World,
    Syndicates,
    Market,
    Wiki,
    Settings,
}

impl View {
    const ALL: [Self; 13] = [
        Self::Dashboard,
        Self::Inventory,
        Self::Foundry,
        Self::Mastery,
        Self::Stats,
        Self::World,
        Self::Syndicates,
        Self::Market,
        Self::Trades,
        Self::Relics,
        Self::Wiki,
        Self::Rivens,
        Self::Settings,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "Tableau de bord",
            Self::Inventory => "Inventaire",
            Self::Relics => "Reliques",
            Self::Foundry => "Fonderie",
            Self::Recipes => "Recettes",
            Self::Goals => "Objectifs",
            Self::Shopping => "À récolter",
            Self::Rivens => "Rivens",
            Self::Mastery => "Maîtrise",
            Self::Incarnon => "Incarnon",
            Self::Roadmap => "Feuille de route",
            Self::Stats => "Statistiques",
            Self::Trades => "Analyse des échanges",
            Self::World => "Monde",
            Self::Syndicates => "Syndicats",
            Self::Market => "Marché",
            Self::Wiki => "Wiki",
            Self::Settings => "Réglages",
        }
    }

    fn is_mastery(self) -> bool {
        matches!(self, Self::Mastery | Self::Roadmap | Self::Incarnon)
    }

    fn is_foundry(self) -> bool {
        FOUNDRY_TABS.iter().any(|&(_, view, _)| view == self)
    }

    fn has_world_data(self) -> bool {
        matches!(self, Self::World | Self::Dashboard)
    }

    fn columns(self) -> Option<[&'static str; 3]> {
        match self {
            Self::Inventory => Some(["Objet", "Catégorie", "Quantité"]),
            Self::Recipes => Some(["Fabrication", "Production", "Coût"]),
            Self::Foundry => Some(["Fabrication", "État", "Échéance"]),
            Self::Mastery => Some(["Équipement", "Collection", "Rang et XP"]),
            _ => None,
        }
    }
}

#[derive(Default)]
struct App {
    relic_catalog: Option<relics::Catalog>,
    relic_job: Option<Receiver<Result<relics::Catalog, String>>>,
    relic_status: String,
    visible_relics: Vec<relics::Group>,
    relic_era: usize,
    relic_squad: usize,
    overlay: Option<overlay::Overlay>,
    overlay_hotkey: bool,
    overlay_target: Option<HWND>,
    path: Option<PathBuf>,
    inventory: Inventory,
    view: View,
    next_deadline: Option<i64>,
    recipes: recipes::RecipeBook,
    visible_recipes: Vec<String>,
    goals: recipes::Counts,
    goals_error: Option<String>,
    import: Option<Import>,
    category: usize,
    sort: usize,
    fonts: Vec<HFONT>,
    source_warning: bool,
    stats: Option<wfhelper_rust::stats::StatsHistory>,
    trade_history: Option<wfhelper_rust::trade_history::TradeHistory>,
    world: Option<world::WorldState>,
    world_job: Option<Receiver<Result<world::WorldState, String>>>,
    world_status: String,
    drops: Option<drops::DropTable>,
    drop_job: Option<Receiver<Result<drops::DropTable, String>>>,
    wiki_status: String,
    market: market_view::MarketView,
    wiki_mode: Option<drops::SearchMode>,
    item_catalog: Option<wfhelper_rust::items::ItemCatalog>,
    visible_items: Vec<usize>,
    card_view: bool,
    card_page: usize,
    card_count: usize,
    selected_item: Option<String>,
    icon_job: Option<IconJob>,
    thumbnails: VecDeque<(String, Option<icon_decode::Thumbnail>)>,
    icon_catalogs:
        std::collections::BTreeMap<&'static str, wfhelper_rust::icon_catalog::IconCatalog>,
    card_icons: bool,
}

thread_local! { static APP: RefCell<App> = RefCell::new(App::default()); }

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn now_ms() -> i64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64
}

fn utc(time: SystemTime) -> Option<String> {
    let since_1601 = time.duration_since(UNIX_EPOCH).ok()? + Duration::from_secs(11_644_473_600);
    let ticks = u64::try_from(since_1601.as_nanos() / 100).ok()?;
    let file_time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut time = unsafe { zeroed() };
    if unsafe { FileTimeToSystemTime(&file_time, &mut time) } == 0 {
        return None;
    }
    Some(format!(
        "{:02}/{:02}/{} à {:02}:{:02}:{:02} UTC",
        time.wDay, time.wMonth, time.wYear, time.wHour, time.wMinute, time.wSecond
    ))
}

unsafe fn label(window: HWND, id: i32, text: &str) {
    let control = GetDlgItem(window, id);
    let mut old = vec![0; GetWindowTextLengthW(control) as usize + 1];
    GetWindowTextW(control, old.as_mut_ptr(), old.len() as i32);
    let new = wide(text);
    if old != new {
        SetWindowTextW(control, new.as_ptr());
    }
}

unsafe fn draw_inventory(window: HWND) {
    let edit = GetDlgItem(window, QUERY);
    let mut query = vec![0; GetWindowTextLengthW(edit) as usize + 1];
    let len = GetWindowTextW(edit, query.as_mut_ptr(), query.len() as i32);
    let query = String::from_utf16_lossy(&query[..len as usize]).to_lowercase();
    let list = GetDlgItem(window, LIST);
    SendMessageW(list, WM_SETREDRAW, 0, 0);
    SendMessageW(list, LB_RESETCONTENT, 0, 0);
    let (visible, total) = APP.with(|app| {
        let mut app = app.borrow_mut();
        let mut visible = 0;
        if app.view == View::Settings {
            let shortcut = if app.overlay_hotkey {
                "Ctrl + Alt + T est actif pour cette session quand Warframe est au premier plan."
            } else {
                "Active le raccourci pour afficher ou masquer les fissures au-dessus de Warframe."
            };
            for entry in [
                "Aperçu de l’overlay au-dessus de WFHelper.",
                shortcut,
                "Actualise l’état du monde pour obtenir les fissures en cours.",
            ] {
                SendMessageW(list, LB_ADDSTRING, 0, wide(entry).as_ptr() as isize);
            }
            return (3, 3);
        }
        if app.view == View::Market {
            for row in &app.market.rows {
                SendMessageW(list, LB_ADDSTRING, 0, wide(&row.text).as_ptr() as isize);
            }
            return (app.market.rows.len(), app.market.rows.len());
        }
        if app.view == View::Roadmap {
            use wfhelper_rust::mastery_roadmap as roadmap;
            let snapshot = app.inventory.snapshot();
            let mastery = mastery::tracked(snapshot);
            let candidates = roadmap::owned_candidates(snapshot, &mastery);
            let roadmap = roadmap::recommend(&candidates);
            let mut rows = Vec::new();
            if let Some(progress) = roadmap::account_progress(snapshot) {
                if let Some(rank) = progress.rank {
                    rows.push(format!("Rang de maîtrise {rank}"));
                }
                if let (Some(done), Some(required)) = (progress.xp_into_rank, progress.xp_required) {
                    rows.push(format!("Prochain rang    ·    {done} / {required} XP"));
                } else {
                    rows.push("Progression chiffrée vers le prochain rang indisponible dans cet export".into());
                }
            }
            for entry in &roadmap.easy {
                let name = item_name(&app, entry.item_type);
                let gain = entry.remaining_xp.map_or_else(|| "Gain à confirmer".into(), |xp| format!("+{xp} XP"));
                let action = match entry.access {
                    Some(wfhelper_rust::mastery_roadmap::Access::Gild) => "Dorer",
                    _ => "Faire progresser",
                };
                rows.push(format!("{name}    ·    {action}    ·    {gain}"));
            }
            for row in &rows {
                if row.to_lowercase().contains(&query) {
                    SendMessageW(list, LB_ADDSTRING, 0, wide(row).as_ptr() as isize);
                    visible += 1;
                }
            }
            return (visible, rows.len());
        }
        if app.view == View::Wiki {
            let Some(drops) = &app.drops else { return (0, 0); };
            if query.trim().is_empty() {
                return (0, drops.rows.len());
            }
            let result = drops.search(query.trim(), app.wiki_mode.unwrap_or(drops::SearchMode::Item), 120);
            for row in &result.rows {
                let acquisition = if row.kind == drops::DropKind::Syndicate {
                    row.standing.map_or_else(|| "Coût inconnu".into(), |standing| format!("{standing} points de réputation"))
                } else {
                    row.chance.map_or_else(|| "Chance inconnue".into(), |chance| format!("{chance:.2} %"))
                };
                let text = wide(&format!("{}    ·    {}    ·    {acquisition}", row.item, row.place));
                SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
            }
            return (result.rows.len(), result.total);
        }
        if app.view == View::Syndicates {
            let rows = match syndicates::report(app.inventory.snapshot()) {
                Ok(report) => {
                    let mut rows = vec![report.daily_cap.map_or_else(
                        || "Plafond quotidien inconnu".to_owned(),
                        |cap| format!("Plafond quotidien    ·    {cap} points"),
                    )];
                    rows.extend(report.rows.into_iter().map(|row| {
                        if !row.standing_known {
                            return format!("{}    ·    Rang et réputation inconnus", row.name);
                        }
                        let rank = row.title.unwrap_or_else(|| format!("Rang {}", row.level));
                        let progress = row.next_level.map_or_else(
                            || "Dernier palier".to_owned(),
                            |_| format!("{} points jusqu’au prochain palier", row.standing_to_next),
                        );
                        format!("{}    ·    {rank}    ·    {} points    ·    {progress}", row.name, row.standing)
                    }));
                    rows
                }
                Err(error) => vec![error],
            };
            for row in &rows {
                if row.to_lowercase().contains(&query) {
                    SendMessageW(list, LB_ADDSTRING, 0, wide(row).as_ptr() as isize);
                    visible += 1;
                }
            }
            return (visible, rows.len());
        }
        if app.view.has_world_data() {
            if app.view == View::Dashboard {
                let summary = if app.inventory.modified().is_some() {
                    format!("Inventaire    ·    {} lignes chargées", app.inventory.rows.len())
                } else {
                    "Inventaire    ·    aucun instantané chargé".into()
                };
                SendMessageW(list, LB_ADDSTRING, 0, wide(&summary).as_ptr() as isize);
                visible += 1;
            }
            let Some(state) = &app.world else { return (visible, visible); };
            let rows = world_rows(state, now_ms());
            let total = visible + rows.len();
            for row in &rows {
                if row.to_lowercase().contains(&query) {
                    SendMessageW(list, LB_ADDSTRING, 0, wide(row).as_ptr() as isize);
                    visible += 1;
                }
            }
            return (visible, total);
        }
        if app.view == View::Trades {
            use wfhelper_rust::trade_history::{TradeDirection, TradeKind};
            let Some(history) = &app.trade_history else {
                return (0, 0);
            };
            for trade in &history.trades {
                let kind = match trade.kind {
                    TradeKind::Sale => "Vente",
                    TradeKind::Purchase => "Achat",
                    TradeKind::Trade => "Échange",
                };
                let names = trade.items.iter().map(|item| {
                    let direction = match item.direction {
                        TradeDirection::Given => "donné",
                        TradeDirection::Received => "reçu",
                        TradeDirection::Unknown => "sens inconnu",
                    };
                    format!("{} ×{} ({direction})", item.display_name, item.quantity)
                }).collect::<Vec<_>>().join(", ");
                let row = format!("{}    ·    {kind}    ·    {} platines    ·    {names}", trade.date, trade.platinum);
                if row.to_lowercase().contains(&query) {
                    SendMessageW(list, LB_ADDSTRING, 0, wide(&row).as_ptr() as isize);
                    visible += 1;
                }
            }
            return (visible, history.trades.len());
        }
        if app.view == View::Stats {
            let Some(history) = &app.stats else {
                let prompt = wide("Ouvre un historique JSON de WFHelper pour consulter les relevés.");
                SendMessageW(list, LB_ADDSTRING, 0, prompt.as_ptr() as isize);
                return (0, 0);
            };
            let mut total = 0;
            for day in history.entries.iter().rev() {
                let activity = format!("{}    ·    {} reliques ouvertes    ·    {} échanges",
                    day.date, day.relics_opened.map(|value| value.to_string()).unwrap_or_else(|| "—".into()),
                    day.daily_trades.map(|value| value.to_string()).unwrap_or_else(|| "—".into()));
                let rows = std::iter::once(activity).chain(day.resources.iter().map(|(id, entry)| {
                    let balance = entry.balance.map_or_else(|| "—".into(), |value| value.to_string());
                    format!("{}    ·    {}    ·    {:+}    ·    Solde {balance}",
                        day.date, wfhelper_rust::stats::resource_label(id), entry.delta)
                }));
                for row in rows {
                    total += 1;
                    if row.to_lowercase().contains(&query) {
                        SendMessageW(list, LB_ADDSTRING, 0, wide(&row).as_ptr() as isize);
                        visible += 1;
                    }
                }
            }
            return (visible, total);
        }
        if app.view == View::Shopping {
            if app.recipes.is_empty() && !app.goals.is_empty() {
                let text = wide("Charge le catalogue dans Recettes pour calculer tes objectifs.");
                SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                return (0, 0);
            }
            let plan = craft_plan(&app, &app.goals, true);
            return match plan {
                Ok(plan) => {
                    let mut total = 0;
                    for (id, req) in plan.blueprints.iter().chain(&plan.ingredients) {
                        if req.missing() == 0 { continue; }
                        total += 1;
                        let name = item_name(&app, id);
                        if [name, id].iter().any(|text| text.to_lowercase().contains(&query)) {
                            let text = wide(&format!("{name}    ·    {} / {} en stock    ·    {} à récolter",
                                req.owned, req.needed, req.missing()));
                            SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                            visible += 1;
                        }
                    }
                    (visible, total)
                }
                Err(error) => {
                    SendMessageW(list, LB_ADDSTRING, 0, wide(&error).as_ptr() as isize);
                    (0, 0)
                }
            };
        }
        if app.view == View::Goals {
            let mut ids = Vec::new();
            for (id, count) in &app.goals {
                let name = app.recipes.get(id).map(|r| item_name(&app, &r.product)).unwrap_or_else(|| item_name(&app, id));
                if [name, id].iter().any(|text| text.to_lowercase().contains(&query)) {
                    let text = wide(&format!("{name}    ·    ×{count} fabrication(s)"));
                    SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                    ids.push(id.clone());
                }
            }
            let counts = (ids.len(), app.goals.len());
            app.visible_recipes = ids;
            if let Some(error) = &app.goals_error {
                SendMessageW(list, LB_ADDSTRING, 0, wide(error).as_ptr() as isize);
            }
            return counts;
        }
        if app.view == View::Incarnon {
            let choices = app.world.as_ref().map(|world| world.circuit_hard_choices.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_or_default();
            let rows = incarnon::project(app.inventory.snapshot(), None, &choices);
            for item in &rows {
                let name = item.item_type.as_deref().map(|id| item_name(&app, id)).unwrap_or(&item.name);
                let owner = if item.weapon_owned { "Détenue" } else if item.ownership_known { "Non détenue" } else { "Possession inconnue" };
                let evolution = item.evolution.map_or_else(|| "—".into(), |rank| rank.to_string());
                if [name, &item.name, owner].iter().any(|text| text.to_lowercase().contains(&query)) {
                    let text = wide(&format!("{name}    ·    {owner}    ·    Adaptateurs ×{}    ·    Évolution {evolution}", item.adapter_count));
                    SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                    visible += 1;
                }
            }
            return (visible, rows.len());
        }
        if app.view == View::Recipes {
            let mut ids = Vec::new();
            for (id, recipe) in &app.recipes {
                let name = item_name(&app, &recipe.product);
                if [name, id].iter().any(|text| text.to_lowercase().contains(&query)) {
                    let text = wide(&format!("{name}\t×{}\t{} crédits", recipe.output, recipe.credits));
                    SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                    ids.push(id.clone());
                }
            }
            let counts = (ids.len(), app.recipes.len());
            app.visible_recipes = ids;
            return counts;
        }
        if app.view == View::Rivens {
            for riven in &app.inventory.rivens {
                let id = riven.weapon.as_deref().unwrap_or(&riven.item_type);
                let name = item_name(&app, id);
                let state = riven.state.label();
                let grade = riven_grade::overall_grade(
                    riven.stats.iter().map(|attribute| (attribute.raw_roll, attribute.positive)),
                ).unwrap_or("—");
                if [name, id, state, riven.kind, grade]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&query))
                {
                    let rank = riven
                        .rank
                        .map_or_else(|| "—".into(), |rank| rank.to_string());
                    let cycles = riven
                        .rerolls
                        .map_or_else(|| "—".into(), |cycles| cycles.to_string());
                    let text = wide(&format!(
                        "{:>6}     {name}     {state} · {}     Rang {rank} · Cycles {cycles} · Note {grade}",
                        riven.quantity, riven.kind
                    ));
                    SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                    visible += 1;
                }
            }
            return (visible, app.inventory.rivens.len());
        }
        if app.view == View::Mastery {
            let rows = mastery::tracked(app.inventory.snapshot());
            for item in &rows {
                let name = item_name(&app, item.item_type);
                let owner = if item.owned {
                    "Dans l’inventaire"
                } else {
                    "Historique"
                };
                if [name, item.item_type, owner]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&query))
                {
                    let rank = item
                        .current_rank
                        .map_or_else(|| "—".into(), |rank| rank.to_string());
                    let xp = item
                        .mastery_xp
                        .map_or_else(|| "—".into(), |xp| xp.to_string());
                    let text = wide(&format!(
                        "{name}\t{owner}\tRang {rank} · {xp} XP"
                    ));
                    SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                    visible += 1;
                }
            }
            return (visible, rows.len());
        }
        if app.view == View::Foundry {
            let now = now_ms();
            let orders = foundry::pending_orders(app.inventory.snapshot());
            app.next_deadline = orders
                .iter()
                .filter_map(|order| order.deadline_ms)
                .filter(|&deadline| deadline > now)
                .min();
            for order in &orders {
                let name = item_name(&app, &order.blueprint);
                let state = match order.status(now) {
                    foundry::DeadlineStatus::Building => "En fabrication",
                    foundry::DeadlineStatus::Ready => "Échéance atteinte",
                    foundry::DeadlineStatus::Unknown => "Échéance inconnue",
                };
                let date = order
                    .deadline_ms
                    .and_then(|ms| u64::try_from(ms).ok())
                    .and_then(|ms| utc(UNIX_EPOCH + Duration::from_millis(ms)))
                    .unwrap_or_default();
                if [name, &order.blueprint, state]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&query))
                {
                    let text = wide(&format!("{name}\t{state}\t{date}"));
                    SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
                    visible += 1;
                }
            }
            return (visible, orders.len());
        }
        if app.view == View::Relics {
            let rows = relics::groups(&app.inventory.rows, app.relic_catalog.as_ref());
            let count = rows.len();
            let matching: Vec<_> = rows.into_iter().filter(|group| {
                (app.relic_era == 0 || relics::ERAS[app.relic_era] == group.era)
                    && group.matches(&query, app.relic_catalog.as_ref())
            }).collect();
            for group in &matching {
                let [intact, exceptional, flawless, radiant] = group.counts;
                let line = if let Some((_, count)) = &group.other {
                    format!("{}\t×{count} · Raffinement inconnu", group.name)
                } else {
                    format!("{}\tInt. {intact}    Exc. {exceptional}    Imp. {flawless}    Écl. {radiant}", group.name)
                };
                SendMessageW(list, LB_ADDSTRING, 0, wide(&line).as_ptr() as isize);
            }
            app.visible_relics = matching;
            return (app.visible_relics.len(), count);
        }
        let (_, allowed) = INVENTORY_FILTERS[app.category];
        let mut rows: Vec<_> = app.inventory.rows.iter().enumerate().filter_map(|(index, (category, id, count))| {
            if !allowed.is_empty() && !allowed.contains(&category.as_str()) { return None; }
            let name = item_name(&app, id);
            let french = category_name(category);
            let key = name.to_lowercase();
            (query.is_empty() || key.contains(&query)
                || id.to_lowercase().contains(&query)
                || category.to_lowercase().contains(&query)
                || french.to_lowercase().contains(&query))
                .then_some((name, french, count, key, index))
        }).collect();
        rows.sort_by(|a, b| {
            match app.sort {
                1 => b.2.cmp(a.2),
                2 => a.1.cmp(b.1),
                _ => std::cmp::Ordering::Equal,
            }.then_with(|| a.3.cmp(&b.3))
        });
        for (name, category, count, _, _) in &rows {
            let text = wide(&format!("{name}\t{category}\t×{count}"));
            SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
        }
        let visible = rows.len();
        app.visible_items = rows.into_iter().map(|(_, _, _, _, index)| index).collect();
        (visible, app.inventory.rows.len())
    });
    SendMessageW(list, WM_SETREDRAW, 1, 0);
    windows_sys::Win32::Graphics::Gdi::InvalidateRect(list, null(), 1);
    APP.with(|app| app.borrow_mut().card_count = visible);
    paint_cards(window);
    label(window, STATUS, &format!("{visible} / {total} lignes"));
    let history_info = APP.with(|app| {
        let app = app.borrow();
        if app.view == View::Relics {
            return if app.relic_status.is_empty() {
                "Charge les tables WFCD pour rechercher par récompense et afficher les chances.".into()
            } else {
                app.relic_status.clone()
            };
        }
        if app.view == View::Market {
            return if app.market.status.is_empty() {
                "Recherche un objet échangeable, puis sélectionne ses offres.".into()
            } else {
                app.market.status.clone()
            };
        }
        if app.view == View::Wiki {
            return if app.wiki_status.is_empty() {
                "Actualise les tables WFCD pour rechercher un objet.".into()
            } else {
                app.wiki_status.clone()
            };
        }
        if app.view.has_world_data() {
            return if app.world_status.is_empty() {
                "Actualise pour consulter les événements PC.".into()
            } else {
                app.world_status.clone()
            };
        }
        if app.view == View::Trades {
            return app.trade_history.as_ref().map_or_else(
                || "Sélectionne un export d’échanges WFHelper.".into(),
                |history| {
                    format!(
                        "{} échanges    ·    {} doublons    ·    {} lignes et {} objets écartés",
                        history.trades.len(),
                        history.duplicate_trades,
                        history.rejected_trades,
                        history.rejected_items
                    )
                },
            );
        }
        if app.view != View::Stats {
            return String::new();
        }
        let Some(history) = &app.stats else {
            return "Sélectionne un export de statistiques WFHelper.".into();
        };
        let days = history
            .entries
            .iter()
            .filter(|day| day.days_played > 0)
            .count();
        let basis = match history.basis {
            wfhelper_rust::stats::DayBasis::LegacyUtc => "Dates de l’export UTC",
            wfhelper_rust::stats::DayBasis::Local => "Dates d’origine de l’export",
        };
        format!("{days} jour(s) d’activité    ·    {basis}")
    });
    label(window, HISTORY_INFO, &history_info);
    selected_detail(window);
}

fn shows_cards(view: View, enabled: bool) -> bool {
    view == View::Relics || (enabled && matches!(view, View::Inventory | View::Recipes))
}

unsafe fn paint_cards(window: HWND) {
    let list = GetDlgItem(window, LIST);
    let (active, page, last, count, selected) = APP.with(|app| {
        let mut app = app.borrow_mut();
        let last = app.card_count.saturating_sub(1) / PAGE_SIZE;
        app.card_page = app.card_page.min(last);
        (
            shows_cards(app.view, app.card_view),
            app.card_page,
            last,
            app.card_count,
            SendMessageW(list, LB_GETCURSEL, 0, 0) as usize,
        )
    });
    for (id, show) in [
        (LIST, !active),
        (CARD_PREV, active && page > 0),
        (CARD_NEXT, active && page < last),
    ] {
        ShowWindow(
            GetDlgItem(window, id),
            if show { SW_SHOWNA } else { SW_HIDE },
        );
    }
    let page_label = if count == 0 {
        "Aucun résultat".into()
    } else {
        format!("Page {} sur {}", page + 1, last + 1)
    };
    label(window, CARD_PAGE, &page_label);
    ShowWindow(
        GetDlgItem(window, CARD_PAGE),
        if active { SW_SHOWNA } else { SW_HIDE },
    );
    ShowWindow(
        GetDlgItem(window, CARD_ICONS),
        if active && APP.with(|app| app.borrow().view != View::Relics) { SW_SHOWNA } else { SW_HIDE },
    );
    for offset in 0..PAGE_SIZE {
        let id = CARD_FIRST + offset as i32;
        let index = page * PAGE_SIZE + offset;
        let show = active && index < count;
        if show {
            let len = SendMessageW(list, LB_GETTEXTLEN, index, 0);
            if len >= 0 {
                let mut text = vec![0u16; len as usize + 1];
                SendMessageW(list, LB_GETTEXT, index, text.as_mut_ptr() as isize);
                let text = String::from_utf16_lossy(&text[..len as usize]);
                let mut fields = text.splitn(3, '\t');
                let title = fields.next().unwrap_or_default();
                let subtitle = fields.collect::<Vec<_>>().join("  ·  ");
                label(window, id, &format!("{title}\n{subtitle}"));
            }
        }
        let control = GetDlgItem(window, id);
        ShowWindow(control, if show { SW_SHOWNA } else { SW_HIDE });
        if show || selected == index {
            InvalidateRect(control, null(), 1);
        }
    }
    queue_card_icon(window);
}

fn card_item(app: &App, index: usize) -> Option<&str> {
    match app.view {
        View::Inventory => Some(
            app.inventory
                .rows
                .get(*app.visible_items.get(index)?)?
                .1
                .as_str(),
        ),
        View::Recipes => Some(
            app.recipes
                .get(app.visible_recipes.get(index)?)?
                .product
                .as_str(),
        ),
        _ => None,
    }
}

unsafe fn queue_card_icon(window: HWND) {
    let next = APP.with(|app| {
        let app = app.borrow();
        if !app.card_icons || !shows_cards(app.view, app.card_view) || app.icon_job.is_some() {
            return None;
        }
        let start = app.card_page * PAGE_SIZE;
        (start..(start + PAGE_SIZE).min(app.card_count))
            .filter_map(|index| card_item(&app, index))
            .find(|id| !app.thumbnails.iter().any(|(cached, _)| cached == id))
            .map(str::to_owned)
    });
    if let Some(item) = next {
        request_icon(window, item, false);
    }
}

unsafe fn select_card(window: HWND, offset: usize) {
    let index = APP.with(|app| app.borrow().card_page * PAGE_SIZE + offset);
    let selected = SendMessageW(GetDlgItem(window, LIST), LB_SETCURSEL, index, 0);
    if selected >= 0 {
        if APP.with(|app| app.borrow().view == View::Relics) {
            show_relic_rewards(window);
        }
        selected_detail(window);
        paint_cards(window);
    }
}

unsafe fn selected_detail(window: HWND) {
    let selected = SendMessageW(GetDlgItem(window, LIST), LB_GETCURSEL, 0, 0) as usize;
    let detail = APP.with(|app| {
        let app = app.borrow();
        match app.view {
            View::Inventory => {
                let index = *app.visible_items.get(selected)?;
                let (category, id, quantity) = app.inventory.rows.get(index)?;
                let title = item_name(&app, id).to_owned();
                let mut line = format!("{} · ×{quantity} en stock", category_name(category));
                if let Some(ducats) = app
                    .item_catalog
                    .as_ref()
                    .and_then(|catalog| catalog.get(id))
                    .and_then(|item| item.ducats)
                {
                    if ducats > 0 {
                        line.push_str(&format!(" · {ducats} ducats par unité"));
                    }
                }
                Some((title, line, id.clone()))
            }
            View::Recipes => {
                let id = app.visible_recipes.get(selected)?;
                let recipe = app.recipes.get(id)?;
                let title = item_name(&app, &recipe.product).to_owned();
                let details = format!(
                    "Production ×{} · {} crédits · {} composants directs",
                    recipe.output,
                    recipe.credits,
                    recipe.ingredients.len()
                );
                Some((title, details, recipe.product.clone()))
            }
            _ => None,
        }
    });
    let (title, line, item) = detail
        .map(|(title, line, item)| (title, line, Some(item)))
        .unwrap_or_else(|| {
            (
                "Détails de la sélection".into(),
                "Sélectionne un objet ou une recette.".into(),
                None,
            )
        });
    APP.with(|app| app.borrow_mut().selected_item = item);
    label(window, DETAIL_TITLE, &title);
    label(window, DETAIL_LINE, &line);
    InvalidateRect(GetDlgItem(window, DETAIL_IMAGE), null(), 1);
}

fn preferred_icon_source(id: &str) -> &'static str {
    let index = if id.starts_with("/Lotus/Weapons/") {
        1
    } else if id.starts_with("/Lotus/Powersuits/") {
        0
    } else if id.contains("VoidProjection") {
        3
    } else if id.starts_with("/Lotus/Upgrades/Mods/") {
        4
    } else if id.contains("Arcane") {
        5
    } else if id.contains("Sentinel") {
        6
    } else {
        2
    };
    wfhelper_rust::icon_catalog::BROWSE_CATEGORY_URLS[index]
}

struct IconReply {
    catalogs: Vec<(&'static str, wfhelper_rust::icon_catalog::IconCatalog)>,
    image: Result<icon_decode::Thumbnail, String>,
}

unsafe fn load_icon(window: HWND) {
    let item = APP.with(|app| app.borrow().selected_item.clone());
    if let Some(item) = item {
        request_icon(window, item, true);
    } else {
        label(window, STATUS, "Sélectionne d’abord un objet");
    }
}

unsafe fn request_icon(window: HWND, item: String, announce: bool) {
    let (send, receiver) = mpsc::channel();
    let status = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.icon_job.is_some() {
            return "Une icône est déjà en cours de chargement".into();
        }
        if app
            .thumbnails
            .iter()
            .any(|(id, image)| id == &item && image.is_some())
        {
            return "Icône Browse.wf chargée".into();
        }
        let known_url = app
            .icon_catalogs
            .values()
            .find_map(|catalog| catalog.get(&item))
            .map(str::to_owned);
        let catalog_source = preferred_icon_source(&item);
        let fallback = wfhelper_rust::icon_catalog::BROWSE_CATEGORY_URLS[2];
        let sources: Vec<_> = [catalog_source, fallback]
            .into_iter()
            .enumerate()
            .filter_map(|(index, source)| {
                (index == 0 || source != catalog_source).then_some(source)
            })
            .filter(|source| !app.icon_catalogs.contains_key(source))
            .collect();
        let lookup = item.clone();
        let task = std::thread::Builder::new().spawn(move || {
            use wfhelper_rust::icon_catalog::IconCatalog;
            let mut catalogs = Vec::new();
            let image = (|| {
                let mut url = known_url;
                let mut error = "Aucune icône trouvée dans ces catégories Browse.wf".to_owned();
                for source in sources {
                    if url.is_some() {
                        break;
                    }
                    match public_data::fetch(source, 16 * 1024 * 1024).and_then(|bytes| {
                        IconCatalog::parse(&bytes).map_err(|error| error.to_string())
                    }) {
                        Ok(index) => {
                            url = index.get(&lookup).map(str::to_owned);
                            catalogs.push((source, index));
                        }
                        Err(cause) => error = cause,
                    }
                }
                let url = url.ok_or(error)?;
                let png = public_data::fetch(&url, 2 * 1024 * 1024)?;
                icon_decode::decode_thumbnail(&png, 54).map_err(|error| error.to_string())
            })();
            let _ = send.send(IconReply { catalogs, image });
        });
        match task {
            Ok(_) => {
                app.icon_job = Some(IconJob {
                    item,
                    result: receiver,
                    announce,
                });
                "Icône Browse.wf en cours de chargement…".to_owned()
            }
            Err(error) => error.to_string(),
        }
    });
    if APP.with(|app| app.borrow().icon_job.is_some()) {
        SetTimer(window, POLL_ICON, 75, None);
    }
    if announce {
        label(window, STATUS, &status);
    }
}

unsafe fn finish_icon(window: HWND) {
    let status = APP.with(|app| {
        let mut app = app.borrow_mut();
        let job = app.icon_job.as_ref()?;
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => IconReply {
                catalogs: Vec::new(),
                image: Err("Chargement de l’icône interrompu".into()),
            },
        };
        let job = app.icon_job.take()?;
        app.icon_catalogs.extend(result.catalogs);
        let status = match &result.image {
            Ok(_) => "Icône Browse.wf chargée".to_owned(),
            Err(error) => error.clone(),
        };
        let announce = job.announce && app.selected_item.as_ref() == Some(&job.item);
        app.thumbnails.retain(|(id, _)| *id != job.item);
        if app.thumbnails.len() >= 96 {
            app.thumbnails.pop_front();
        }
        app.thumbnails.push_back((job.item, result.image.ok()));
        Some((announce, status))
    });
    if let Some((announce, status)) = status {
        KillTimer(window, POLL_ICON);
        if announce {
            label(window, STATUS, &status);
        }
        InvalidateRect(GetDlgItem(window, DETAIL_IMAGE), null(), 1);
        paint_cards(window);
    }
}

unsafe fn draw_detail_image(item: &DRAWITEMSTRUCT) {
    theme::fill(item.hDC, &item.rcItem, Surface::Panel);
    APP.with(|app| {
        let app = app.borrow();
        let Some(id) = &app.selected_item else {
            return;
        };
        if let Some(image) = thumbnail(&app, id) {
            draw_thumbnail(item.hDC, &item.rcItem, image);
        }
    });
}

fn thumbnail<'a>(app: &'a App, id: &str) -> Option<&'a icon_decode::Thumbnail> {
    app.thumbnails
        .iter()
        .find(|(cached, _)| cached == id)?
        .1
        .as_ref()
}

unsafe fn draw_thumbnail(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    rect: &RECT,
    image: &icon_decode::Thumbnail,
) {
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of_val(&info.bmiHeader) as u32;
    info.bmiHeader.biWidth = image.width as i32;
    info.bmiHeader.biHeight = -(image.height as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut pixels = null_mut();
    let bitmap = CreateDIBSection(hdc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
    if bitmap.is_null() {
        return;
    }
    if pixels.is_null() {
        DeleteObject(bitmap as _);
        return;
    }
    let dc = CreateCompatibleDC(hdc);
    if !dc.is_null() {
        std::ptr::copy_nonoverlapping(
            image.pixels.as_ptr(),
            pixels.cast::<u8>(),
            image.pixels.len(),
        );
        let prior = SelectObject(dc, bitmap as _);
        let w = image.width as i32;
        let h = image.height as i32;
        let x = rect.left + (rect.right - rect.left - w) / 2;
        let y = rect.top + (rect.bottom - rect.top - h) / 2;
        AlphaBlend(
            hdc,
            x,
            y,
            w,
            h,
            dc,
            0,
            0,
            w,
            h,
            BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            },
        );
        SelectObject(dc, prior);
        DeleteDC(dc);
    }
    DeleteObject(bitmap as _);
}

fn item_name<'a>(app: &'a App, id: &'a str) -> &'a str {
    catalog::localized(id)
        .or_else(|| {
            app.item_catalog
                .as_ref()?
                .get(id)
                .map(|item| item.name.as_str())
        })
        .unwrap_or_else(|| id.rsplit('/').next().unwrap_or(id))
}

fn world_rows(state: &world::WorldState, now: i64) -> Vec<String> {
    let mut rows = Vec::new();
    for cycle in &state.cycles {
        let name = match cycle.kind {
            world::CycleKind::Earth => "Terre",
            world::CycleKind::Cetus => "Cetus",
            world::CycleKind::OrbVallis => "Vallée Orbis",
            world::CycleKind::Cambion => "Puy de Cambion",
            world::CycleKind::Duviri => "Duviri",
        };
        rows.push(format!(
            "{name}    ·    {}    ·    {}",
            cycle.state,
            time_left(cycle.end_ms, now)
        ));
    }
    if let Some(baro) = &state.baro {
        let (status, deadline) = if now < baro.start_ms {
            ("Arrivée", baro.start_ms)
        } else if now < baro.end_ms {
            ("Départ", baro.end_ms)
        } else {
            ("Visite terminée", baro.end_ms)
        };
        rows.push(format!(
            "{}    ·    {}    ·    {status} : {}",
            baro.character,
            baro.location,
            time_left(deadline, now)
        ));
        if now >= baro.start_ms && now < baro.end_ms {
            for offer in &baro.inventory {
                let ducats = offer
                    .ducats
                    .map_or_else(|| "—".into(), |value| value.to_string());
                let credits = offer
                    .credits
                    .map_or_else(|| "—".into(), |value| value.to_string());
                rows.push(format!(
                    "Baro    ·    {}    ·    {ducats} ducats    ·    {credits} crédits",
                    offer.item
                ));
            }
        }
    }
    if !state.circuit_hard_choices.is_empty() {
        rows.push(format!(
            "Circuit — Route de l’Acier    ·    {}",
            state.circuit_hard_choices.join(", ")
        ));
    }
    for fissure in &state.fissures {
        let mode = match fissure.mode {
            world::FissureMode::Normal => "Fissure",
            world::FissureMode::SteelPath => "Fissure · Route de l’Acier",
            world::FissureMode::VoidStorm => "Tempête du Néant",
            world::FissureMode::SteelPathStorm => "Tempête · Route de l’Acier",
        };
        rows.push(format!(
            "{mode}    ·    {}    ·    {}    ·    {}    ·    {}",
            fissure.tier,
            fissure.node,
            fissure.mission,
            time_left(fissure.end_ms, now)
        ));
    }
    rows
}

fn time_left(end: i64, now: i64) -> String {
    let remaining = end.saturating_sub(now);
    if remaining <= 0 {
        return "Expiré".into();
    }
    let minutes = remaining.saturating_add(59_999) / 60_000;
    if minutes >= 60 {
        format!("{} h {:02} min", minutes / 60, minutes % 60)
    } else {
        format!("{minutes} min")
    }
}

unsafe fn update_world(window: HWND) {
    let (send, receiver) = mpsc::channel();
    let started = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.world_job.is_some() {
            return false;
        }
        match std::thread::Builder::new().spawn(move || {
            let result = public_data::fetch(world::PC_ENDPOINT, 8 * 1024 * 1024)
                .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string()))
                .and_then(|payload| {
                    world::parse(&payload, now_ms()).map_err(|error| error.to_string())
                });
            let _ = send.send(result);
        }) {
            Ok(_) => {
                app.world_job = Some(receiver);
                app.world_status = "Actualisation en cours…".into();
                true
            }
            Err(error) => {
                app.world_status = format!("Actualisation impossible · {error}");
                false
            }
        }
    });
    if started {
        SetTimer(window, POLL_WORLD, 75, None);
    }
    draw_inventory(window);
}

unsafe fn update_wiki(window: HWND) {
    let (send, receiver) = mpsc::channel();
    let started = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.drop_job.is_some() {
            return false;
        }
        match std::thread::Builder::new().spawn(move || {
            let result = public_data::fetch(
                "https://drops.warframestat.us/data/all.json",
                32 * 1024 * 1024,
            )
            .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string()))
            .and_then(|data| drops::parse(&data));
            let _ = send.send(result);
        }) {
            Ok(_) => {
                app.drop_job = Some(receiver);
                app.wiki_status = "Chargement des tables WFCD…".into();
                true
            }
            Err(error) => {
                app.wiki_status = format!("Chargement impossible · {error}");
                false
            }
        }
    });
    if started {
        SetTimer(window, POLL_WIKI, 75, None);
    }
    draw_inventory(window);
}

unsafe fn finish_wiki(window: HWND) {
    let finished = APP.with(|app| {
        let mut app = app.borrow_mut();
        let Some(job) = &app.drop_job else {
            return true;
        };
        let result = match job.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("Chargement interrompu".into()),
        };
        app.drop_job = None;
        match result {
            Ok(table) => {
                app.wiki_status = format!(
                    "WFCD · {} sources · recherche locale par objet, lieu:… ou ennemi:…",
                    table.rows.len()
                );
                app.drops = Some(table);
            }
            Err(error) => {
                app.wiki_status = if app.drops.is_some() {
                    format!("{error} · tables précédentes conservées")
                } else {
                    error
                };
            }
        }
        true
    });
    if finished {
        KillTimer(window, POLL_WIKI);
        if APP.with(|app| app.borrow().view == View::Wiki) {
            draw_inventory(window);
        }
    }
}

unsafe fn finish_world(window: HWND) {
    let finished = APP.with(|app| {
        let mut app = app.borrow_mut();
        let Some(job) = &app.world_job else {
            return true;
        };
        let result = match job.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("Actualisation interrompue".into()),
        };
        app.world_job = None;
        match result {
            Ok(state) => {
                let date = state
                    .source_timestamp_ms
                    .and_then(|ms| u64::try_from(ms).ok())
                    .and_then(|ms| UNIX_EPOCH.checked_add(Duration::from_millis(ms)))
                    .and_then(utc);
                app.world_status = format!(
                    "WFCD · PC · {}",
                    date.unwrap_or_else(|| "Date source inconnue".into())
                );
                app.world = Some(state);
            }
            Err(error) => {
                app.world_status = if app.world.is_some() {
                    format!("{error} · dernier relevé conservé")
                } else {
                    error
                };
            }
        }
        true
    });
    if finished {
        KillTimer(window, POLL_WORLD);
        if APP.with(|app| app.borrow().view.has_world_data()) {
            draw_inventory(window);
        }
    }
}

fn craft_plan(
    app: &App,
    goals: &recipes::Counts,
    expand: bool,
) -> Result<recipes::CraftPlan, String> {
    if app.inventory.modified().is_none() {
        return Err("Ouvre un inventaire pour comparer les quantités.".into());
    }
    let mut stock = recipes::Counts::new();
    for (category, item, count) in &app.inventory.rows {
        if matches!(
            category.as_str(),
            "MiscItems" | "Recipes" | "Consumables" | "Suits" | "LongGuns" | "Pistols" | "Melee"
        ) {
            let owned = stock.entry(item.clone()).or_default();
            *owned = (*owned).max(*count);
        }
    }
    let mut pending = recipes::Counts::new();
    for order in foundry::pending_orders(app.inventory.snapshot()) {
        *pending.entry(order.blueprint).or_default() += 1;
    }
    if expand {
        recipes::plan_craft_chain(&app.recipes, &stock, &pending, goals)
            .map(|chain| chain.requirements)
    } else {
        recipes::plan_crafts(&app.recipes, &stock, &pending, goals)
    }
}

unsafe fn edit_goal(window: HWND, add: bool) {
    let list = GetDlgItem(window, LIST);
    let selection = SendMessageW(list, LB_GETCURSEL, 0, 0);
    let result = APP.with(|app| -> Result<bool, String> {
        let mut app = app.borrow_mut();
        if !matches!(app.view, View::Recipes | View::Goals) {
            return Ok(false);
        }
        let Some(id) = app.visible_recipes.get(selection as usize).cloned() else {
            return Ok(false);
        };
        if let Some(error) = &app.goals_error {
            return Err(error.clone());
        }
        let mut next = app.goals.clone();
        if add {
            let count = next.entry(id).or_default();
            *count = count.saturating_add(1);
        } else if let Some(count) = next.get_mut(&id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                next.remove(&id);
            }
        }
        let path = goal_file::default_path().ok_or("Dossier d’objectifs indisponible")?;
        goal_file::replace(&path, &app.goals, &next)?;
        app.goals = next;
        Ok(true)
    });
    if let Err(error) = &result {
        MessageBoxW(
            window,
            wide(error).as_ptr(),
            wide("Objectifs de fabrication").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
    if matches!(result, Ok(true)) {
        draw_inventory(window);
        SendMessageW(list, LB_SETCURSEL, selection as usize, 0);
        if APP.with(|app| app.borrow().view == View::Recipes) {
            label(
                window,
                STATUS,
                "Objectif mis à jour · voir Objectifs et À récolter",
            );
        }
    }
}

fn category_name(category: &str) -> &str {
    match category {
        "Suits" => "Warframes",
        "LongGuns" => "Armes principales",
        "Pistols" => "Armes secondaires",
        "Melee" => "Mêlée",
        "Sentinels" => "Compagnons",
        "Upgrades" | "RawUpgrades" => "Mods",
        "Recipes" => "Schémas",
        "MiscItems" => "Objets divers",
        "Consumables" => "Consommables",
        "LevelKeys" => "Clés",
        _ => category,
    }
}

unsafe fn start_import(window: HWND) {
    let started = APP.with(|cell| {
        let mut app = cell.borrow_mut();
        if app.import.is_some() {
            return Ok(false);
        }
        let Some(path) = app.path.clone() else {
            return Err("Ouvre un fichier d’inventaire JSON.".to_owned());
        };
        let stamp = app.inventory.stamp_for(&path);
        let source = path.clone();
        let (send, result) = mpsc::channel();
        std::thread::Builder::new()
            .name("lecture-inventaire".into())
            .spawn(move || {
                let _ = send.send(Inventory::load(&source, stamp));
            })
            .map_err(|error| error.to_string())?;
        app.import = Some(Import { path, result });
        Ok(true)
    });
    match started {
        Ok(true) => {
            SetTimer(window, POLL_IMPORT, 75, None);
        }
        Ok(false) => {}
        Err(message) => label(window, SOURCE, &message),
    }
}

unsafe fn finish_import(window: HWND) {
    let report = APP.with(|cell| {
        let mut app = cell.borrow_mut();
        let job = app.import.as_ref()?;
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Lecture interrompue".into()),
        };
        let job = app.import.take()?;
        let mut changed = false;
        if app.path.as_ref() != Some(&job.path) {
            return Some((false, None, true));
        }
        let source = job.path.file_name().unwrap_or_default().to_string_lossy();
        app.source_warning = result.is_err();
        let message = match result {
            Ok(next) => {
                if let Some(inventory) = next {
                    app.inventory = inventory;
                    changed = true;
                }
                let date = app
                    .inventory
                    .modified()
                    .and_then(utc)
                    .unwrap_or_else(|| "Date inconnue".into());
                format!("{source}   ·   {date}")
            }
            Err(error) => match app.inventory.modified().and_then(utc) {
                Some(date) => {
                    format!("Lecture refusée de {source} · stock affiché du {date} · {error}")
                }
                None => format!("Lecture impossible de {source} · {error}"),
            },
        };
        Some((changed, Some(message), false))
    });
    let Some((changed, message, restart)) = report else {
        return;
    };
    KillTimer(window, POLL_IMPORT);
    if let Some(message) = message {
        label(window, SOURCE, &message);
    }
    if changed {
        draw_inventory(window);
    }
    if restart {
        start_import(window);
    }
}

unsafe fn pick_json(window: HWND, save: bool) -> Option<PathBuf> {
    let filter = wide("Fichier JSON\0*.json\0");
    let mut buffer = vec![0u16; 32_768];
    let mut dialog: OPENFILENAMEW = zeroed();
    dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = window;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = buffer.as_mut_ptr();
    dialog.nMaxFile = buffer.len() as u32;
    let extension = wide("json");
    dialog.lpstrDefExt = extension.as_ptr();
    dialog.Flags = OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let selected = if save {
        GetSaveFileNameW(&mut dialog)
    } else {
        dialog.Flags |= OFN_FILEMUSTEXIST;
        GetOpenFileNameW(&mut dialog)
    };
    if selected == 0 {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0)?;
    Some(PathBuf::from(OsString::from_wide(&buffer[..end])))
}

unsafe fn export_inventory(window: HWND) {
    if !APP.with(|app| app.borrow().inventory.modified().is_some()) {
        label(window, STATUS, "Ouvre d’abord un inventaire à exporter.");
        return;
    }
    let Some(path) = pick_json(window, true) else {
        return;
    };
    let result = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                "Ce fichier existe déjà. Choisis un nouveau nom.".into()
            } else {
                error.to_string()
            }
        })
        .and_then(|file| {
            let mut writer = BufWriter::new(file);
            let result = APP
                .with(|app| app.borrow().inventory.export_json(&mut writer))
                .and_then(|()| writer.flush().map_err(|error| error.to_string()));
            drop(writer);
            if result.is_err() {
                let _ = fs::remove_file(&path);
            }
            result
        });
    match result {
        Ok(()) => label(window, STATUS, "Inventaire exporté en JSON."),
        Err(error) => {
            MessageBoxW(
                window,
                wide(&error).as_ptr(),
                wide("Exporter l’inventaire").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
}

fn read_json(path: &Path) -> Result<serde_json::Value, String> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Fichier JSON trop volumineux".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn read_recipes(path: &Path) -> Result<recipes::RecipeBook, String> {
    recipes::parse_recipe_export(&read_json(path)?)
}

unsafe fn recipe_details(window: HWND) {
    let selected = SendMessageW(GetDlgItem(window, LIST), LB_GETCURSEL, 0, 0);
    let details = APP.with(|app| {
        let app = app.borrow();
        if app.view != View::Recipes {
            return None;
        }
        let id = app.visible_recipes.get(selected as usize)?;
        let recipe = app.recipes.get(id)?;
        let title = item_name(&app, &recipe.product);
        let mut lines = vec![format!(
            "Production ×{} · {} crédits",
            recipe.output, recipe.credits
        )];
        if app.inventory.modified().is_some() {
            let goals = recipes::Counts::from([(id.clone(), 1)]);
            match craft_plan(&app, &goals, false) {
                Ok(plan) => {
                    for (item, req) in plan.blueprints.iter().chain(&plan.ingredients) {
                        lines.push(format!(
                            "{}    {}/{} · {} manquant",
                            item_name(&app, item),
                            req.owned,
                            req.needed,
                            req.missing()
                        ));
                    }
                }
                Err(error) => lines.push(error),
            }
        } else {
            lines.push("Ouvre un inventaire pour comparer les quantités.".into());
            for (item, needed) in &recipe.ingredients {
                lines.push(format!("{needed} × {}", item_name(&app, item)));
            }
        }
        Some((wide(title), wide(&lines.join("\r\n"))))
    });
    if let Some((title, text)) = details {
        MessageBoxW(window, text.as_ptr(), title.as_ptr(), MB_OK);
    }
}

unsafe fn layout(window: HWND) {
    let mut r: RECT = zeroed();
    GetClientRect(window, &mut r);
    let left = 200;
    let width = (r.right - left - 18).max(1);
    let view = APP.with(|app| app.borrow().view);
    let recipes = view == View::Recipes;
    let goals = view == View::Goals;
    let inventory = view == View::Inventory;
    let has_detail = inventory || recipes;
    let cards = APP.with(|app| shows_cards(view, app.borrow().card_view));
    let mastery = view.is_mastery();
    let foundry = view.is_foundry();
    let wiki = view == View::Wiki;
    let market = view == View::Market;
    let relics = view == View::Relics;
    let settings = view == View::Settings;
    let (market_rank, market_subtype) = APP.with(|app| {
        let app = app.borrow();
        app.market.selection.as_ref().map_or((false, false), |selection| {
            (selection.ranks.is_some(), !selection.subtypes.is_empty())
        })
    });
    let market_filters = market && (market_rank || market_subtype);
    let history = relics || view.has_world_data() || matches!(view, View::Stats | View::Trades | View::Wiki | View::Market);
    let columns = if cards { None } else { view.columns() };
    let list_top = if foundry && (recipes || goals) {
        if columns.is_some() { 220 } else { 196 }
    } else if foundry || wiki || market_filters || relics {
        186
    } else if columns.is_some() {
        186
    } else if inventory || recipes || goals || history || mastery {
        163
    } else {
        128
    };
    let catalog_width = if recipes || history || inventory {
        157
    } else {
        0
    };
    for (id, x, y, w, h) in [
        (BRAND, 16, 20, 148, 32),
        (HEADING, left, 16, width, 34),
        (OPEN, left + width - 150, 88, 150, 28),
        (CATALOG, left + width - 307, 88, 147, 28),
        (HISTORY, left + width - 307, 88, 147, 28),
        (UPDATE_WORLD, left + width - 307, 88, 147, 28),
        (COLLECTION, left, 124, 125, 29),
        (ROADMAP, left + 135, 124, 140, 29),
        (INCARNONS, left + 285, 124, 110, 29),
        (HISTORY_INFO, left, if wiki || market_filters || relics { 157 } else { 130 }, width, 22),
        (MARKET_SEARCH, left + width - 307, 88, 147, 28),
        (MARKET_OFFERS, left + width - 150, 88, 150, 28),
        (MARKET_ITEM, left + width - 124, r.bottom - 64, 124, 26),
        (MARKET_RANK, left, 124, 142, 220),
        (MARKET_SUBTYPE, left + if market_rank { 152 } else { 0 }, 124, 170, 220),
        (PREVIEW_OVERLAY, left, 88, 172, 28),
        (ENABLE_OVERLAY_HOTKEY, left + 182, 88, 242, 28),
        (RELIC_LOAD, left + width - 307, 88, 147, 28),
        (RELIC_REWARDS, left + width - 150, 88, 150, 28),
        (RELIC_ERA, left, 124, 142, 175),
        (RELIC_SQUAD, left + 152, 124, 218, 150),
        (QUERY, left, 88, (width - 160 - catalog_width).max(1), 28),
        (SOURCE, left, 57, width, 23),
        (CATEGORY, left, 124, 146, 230),
        (SORT, left + 155, 124, 145, 150),
        (EXPORT, left + width - 132, 124, 132, 28),
        (ITEM_CATALOG, left + width - 307, 88, 147, 28),
        (ADD_GOAL, left, 157, 150, 28),
        (REMOVE_GOAL, left + 162, 157, 150, 28),
        (
            LIST,
            left,
            list_top,
            width,
            (r.bottom - list_top - if has_detail { 102 } else { 34 }).max(1),
        ),
        (STATUS, left, (r.bottom - 27).max(0), width, 22),
        (DETAIL_IMAGE, left, r.bottom - 95, 63, 61),
        (DETAIL_TITLE, left + 71, r.bottom - 91, width - 200, 25),
        (DETAIL_LINE, left + 71, r.bottom - 62, width - 200, 23),
        (SHOW_ICON, left + width - 124, r.bottom - 94, 124, 26),
        (CARD_TOGGLE, left + width - 150, if recipes { 157 } else { 124 }, 150, 28),
        (CARD_PREV, left, r.bottom - 129, 106, 25),
        (CARD_NEXT, left + 116, r.bottom - 129, 106, 25),
        (CARD_PAGE, left + 237, r.bottom - 124, 160, 22),
        (CARD_ICONS, left + width - 152, r.bottom - 129, 152, 25),
        (DETAILS, left + width - 124, r.bottom - 64, 124, 26),
    ] {
        MoveWindow(GetDlgItem(window, id), x, y, w, h, 1);
    }
    for (id, show) in [
        (OPEN, !market && !settings && !relics),
        (RELIC_LOAD, relics),
        (RELIC_REWARDS, relics),
        (RELIC_ERA, relics),
        (RELIC_SQUAD, relics),
        (QUERY, !settings),
        (PREVIEW_OVERLAY, settings),
        (ENABLE_OVERLAY_HOTKEY, settings),
        (MARKET_SEARCH, market),
        (MARKET_OFFERS, market),
        (MARKET_ITEM, inventory),
        (MARKET_RANK, market && market_rank),
        (MARKET_SUBTYPE, market && market_subtype),
    ] {
        ShowWindow(GetDlgItem(window, id), if show { SW_SHOWNA } else { SW_HIDE });
    }
    let card_columns = if relics { 2 } else { 3 };
    let card_width = (width - 11 * (card_columns - 1)) / card_columns;
    let card_height = if relics {
        ((r.bottom - list_top - 92) / 3).max(64)
    } else {
        ((r.bottom - list_top - 146) / 2).max(38)
    };
    for index in 0..PAGE_SIZE as i32 {
        MoveWindow(
            GetDlgItem(window, CARD_FIRST + index),
            left + (index % card_columns) * (card_width + 11),
            list_top + (index / card_columns) * (card_height + 8),
            card_width,
            card_height,
            1,
        );
    }
    if relics {
        for id in [CARD_PREV, CARD_NEXT, CARD_PAGE] {
            let (x, w) = match id {
                CARD_PREV => (left, 106),
                CARD_NEXT => (left + 116, 106),
                _ => (left + 237, 160),
            };
            MoveWindow(GetDlgItem(window, id), x, r.bottom - 60, w, 25, 1);
        }
    }
    for (index, _) in View::ALL.iter().enumerate() {
        MoveWindow(
            GetDlgItem(window, NAV + index as i32),
            12,
            67 + 32 * index as i32,
            158,
            29,
            1,
        );
    }
    for (tabs, is_visible) in [
        (FOUNDRY_TABS.map(|(id, _, _)| id).as_slice(), foundry),
        (WIKI_TABS.map(|(id, _, _)| id).as_slice(), wiki),
    ] {
        for (index, &id) in tabs.iter().enumerate() {
            let control = GetDlgItem(window, id);
            MoveWindow(control, left + 115 * index as i32, 124, 106, 28, 1);
            ShowWindow(control, if is_visible { SW_SHOWNA } else { SW_HIDE });
            InvalidateRect(control, null(), 1);
        }
    }
    ShowWindow(
        GetDlgItem(window, CATALOG),
        if recipes { SW_SHOWNA } else { SW_HIDE },
    );
    ShowWindow(
        GetDlgItem(window, HISTORY),
        if matches!(view, View::Stats | View::Trades) {
            SW_SHOWNA
        } else {
            SW_HIDE
        },
    );
    ShowWindow(
        GetDlgItem(window, HISTORY_INFO),
        if history { SW_SHOWNA } else { SW_HIDE },
    );
    ShowWindow(
        GetDlgItem(window, UPDATE_WORLD),
        if view.has_world_data() || wiki {
            SW_SHOWNA
        } else {
            SW_HIDE
        },
    );
    if view.has_world_data() || wiki {
        label(
            window,
            UPDATE_WORLD,
            if view == View::Wiki {
                "Charger le butin"
            } else {
                "Actualiser le monde"
            },
        );
    }
    for (index, x) in [5, 308, 469].into_iter().enumerate() {
        let id = COL_ONE + index as i32;
        if let Some(titles) = columns {
            label(window, id, titles[index]);
            MoveWindow(GetDlgItem(window, id), left + x, list_top - 23, 140, 21, 1);
        }
        ShowWindow(
            GetDlgItem(window, id),
            if columns.is_some() {
                SW_SHOWNA
            } else {
                SW_HIDE
            },
        );
    }
    for id in [COLLECTION, ROADMAP, INCARNONS] {
        ShowWindow(
            GetDlgItem(window, id),
            if mastery { SW_SHOWNA } else { SW_HIDE },
        );
        InvalidateRect(GetDlgItem(window, id), null(), 1);
    }
    for id in [CATEGORY, SORT] {
        ShowWindow(
            GetDlgItem(window, id),
            if inventory { SW_SHOWNA } else { SW_HIDE },
        );
    }
    for id in [DETAIL_TITLE, DETAIL_LINE, DETAIL_IMAGE, SHOW_ICON] {
        ShowWindow(
            GetDlgItem(window, id),
            if has_detail { SW_SHOWNA } else { SW_HIDE },
        );
    }
    ShowWindow(
        GetDlgItem(window, DETAILS),
        if recipes { SW_SHOWNA } else { SW_HIDE },
    );
    ShowWindow(
        GetDlgItem(window, ITEM_CATALOG),
        if inventory { SW_SHOWNA } else { SW_HIDE },
    );
    ShowWindow(
        GetDlgItem(window, EXPORT),
        if inventory { SW_SHOWNA } else { SW_HIDE },
    );
    if inventory {
        MoveWindow(GetDlgItem(window, CARD_TOGGLE), left + 308, 124, 76, 28, 1);
    }
    label(window, CARD_TOGGLE, if cards { "Liste" } else { "Cartes" });
    ShowWindow(
        GetDlgItem(window, CARD_TOGGLE),
        if has_detail { SW_SHOWNA } else { SW_HIDE },
    );
    paint_cards(window);
    ShowWindow(
        GetDlgItem(window, ADD_GOAL),
        if recipes || goals { SW_SHOWNA } else { SW_HIDE },
    );
    ShowWindow(
        GetDlgItem(window, REMOVE_GOAL),
        if goals { SW_SHOWNA } else { SW_HIDE },
    );
}

unsafe fn select_view(window: HWND, view: View) {
    if view != View::Settings {
        APP.with(|app| {
            let app = app.borrow();
            if app.overlay_target.is_none() {
                if let Some(overlay) = &app.overlay {
                    overlay.hide();
                }
            }
        });
        label(window, PREVIEW_OVERLAY, "Aperçu de l’overlay");
    }
    APP.with(|app| {
        let mut app = app.borrow_mut();
        app.view = view;
        app.card_page = 0;
    });
    SetWindowTextW(window, wide(&format!("WFHelper Rust · {}", view.title())).as_ptr());
    label(window, HEADING, view.title());
    for index in 0..View::ALL.len() {
        InvalidateRect(GetDlgItem(window, NAV + index as i32), null(), 1);
    }
    SetWindowTextW(GetDlgItem(window, QUERY), wide("").as_ptr());
    layout(window);
    draw_inventory(window);
    if view == View::Relics && APP.with(|app| app.borrow().relic_status.is_empty()) {
        load_relic_catalog(window);
    }
}

unsafe fn load_relic_catalog(window: HWND) {
    let (send, receive) = mpsc::channel();
    let started = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.relic_job.is_some() {
            return false;
        }
        match std::thread::Builder::new().spawn(move || {
            const URL: &str = "https://cdn.jsdelivr.net/npm/@wfcd/items@1.1276.6/data/json/Relics.json";
            let result = public_data::fetch(URL, 12 * 1024 * 1024)
                .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string()))
                .and_then(|value| relics::Catalog::parse(&value));
            let _ = send.send(result);
        }) {
            Ok(_) => {
                app.relic_job = Some(receive);
                app.relic_status = "Chargement des tables WFCD…".into();
                true
            }
            Err(error) => {
                app.relic_status = error.to_string();
                false
            }
        }
    });
    if started {
        SetTimer(window, POLL_RELICS, 75, None);
    }
    draw_inventory(window);
}

unsafe fn show_relic_rewards(window: HWND) {
    let index = SendMessageW(GetDlgItem(window, LIST), LB_GETCURSEL, 0, 0) as usize;
    let (title, body) = APP.with(|app| {
        let app = app.borrow();
        let Some(group) = app.visible_relics.get(index) else {
            return ("Récompenses".into(), "Sélectionne une relique.".into());
        };
        let Some(catalog) = &app.relic_catalog else {
            return ("Récompenses".into(), "Charge d’abord les tables WFCD.".into());
        };
        let entries: Vec<_> = group.variants.iter().enumerate()
            .filter_map(|(slot, id)| Some((Some(slot), catalog.get(id.as_deref()?)?)))
            .chain(group.other.iter().filter_map(|(id, _)| Some((None, catalog.get(id)?))))
            .collect();
        let Some((_, first)) = entries.first() else {
            return (group.name.clone(), "Récompenses inconnues dans ce catalogue.".into());
        };
        let players = app.relic_squad as u8 + 1;
        let state = match first.vaulted {
            Some(true) => "Archivée",
            Some(false) => "Non archivée",
            None => "Disponibilité inconnue",
        };
        let mode = if players == 1 { "Solo".into() } else { format!("{players} joueurs · même raffinement") };
        let mut rows = vec![format!("WFCD · {state} · {mode}"), String::new()];
        let mut reward_names = std::collections::BTreeSet::new();
        for reward in entries.iter().flat_map(|(_, entry)| &entry.rewards)
            .filter(|reward| reward_names.insert(reward.name.as_str()))
        {
            let odds = entries.iter().filter_map(|(slot, entry)| {
                let chance = entry.rewards.iter().find(|candidate| candidate.name == reward.name)?.chance;
                let label = slot.map_or("Inconnu", |slot| relics::QUALITY_LABELS[slot]);
                Some(format!("{label} {:.2} %", relics::shared_chance(chance, players)))
            }).collect::<Vec<_>>().join("   ·   ");
            let rarity = match reward.rarity.as_deref() {
                Some("Common") => " · Commune",
                Some("Uncommon") => " · Peu commune",
                Some("Rare") => " · Rare",
                _ => "",
            };
            rows.push(format!("{}{rarity}\n{odds}\n", reward.name));
        }
        (group.name.clone(), rows.join("\n"))
    });
    MessageBoxW(window, wide(&body).as_ptr(), wide(&title).as_ptr(), MB_OK);
}

unsafe fn toggle_overlay(window: HWND, game: bool) {
    let target = if game {
        let Some(game_window) = overlay::foreground_game() else { return; };
        Some(game_window)
    } else {
        None
    };
    let result = APP.with(|app| {
        let mut app = app.borrow_mut();
        if app.overlay.is_none() {
            app.overlay = Some(overlay::Overlay::new(window)?);
        }
        let overlay = app.overlay.as_ref().unwrap();
        if overlay.is_visible() && app.overlay_target == target {
            overlay.hide();
            app.overlay_target = None;
            return Ok(false);
        }
        let now = now_ms();
        let mut fissures = app.world.as_ref().into_iter()
            .flat_map(|state| &state.fissures)
            .filter(|fissure| fissure.end_ms > now);
        let body = fissures.by_ref().take(3)
            .map(|fissure| format!("{} · {} · {}", fissure.tier, fissure.node, time_left(fissure.end_ms, now)))
            .collect::<Vec<_>>().join("\n");
        let body = if body.is_empty() {
            "Aucune fissure dans le dernier relevé. Actualise le Monde dans WFHelper.".into()
        } else {
            body
        };
        if let Some(target) = target {
            overlay.show_in_game(target, "Fissures actives", &body)?;
        } else {
            overlay.show_preview("Aperçu · Fissures actives", &body)?;
        }
        app.overlay_target = target;
        Ok::<_, overlay::OverlayError>(true)
    });
    match result {
        Ok(true) if game => { SetTimer(window, POLL_OVERLAY, 150, None); }
        Ok(visible) => {
            KillTimer(window, POLL_OVERLAY);
            label(window, PREVIEW_OVERLAY, if visible { "Masquer l’aperçu" } else { "Aperçu de l’overlay" });
        }
        Err(error) => label(window, STATUS, &error.to_string()),
    }
}

unsafe fn request_market(window: HWND, request: market_view::Request) {
    let loading = APP.with(|app| {
        let mut app = app.borrow_mut();
        app.market.request(request);
        app.market.is_loading()
    });
    if loading {
        SetTimer(window, POLL_MARKET, 75, None);
    }
    layout(window);
    draw_inventory(window);
}

unsafe fn open_market_offers(window: HWND) {
    let selected = SendMessageW(GetDlgItem(window, LIST), LB_GETCURSEL, 0, 0) as usize;
    let request = APP.with(|app| {
        let app = app.borrow();
        if let Some(slug) = app.market.rows.get(selected).and_then(|row| row.slug.clone()) {
            return Some(market_view::Request::Offers(slug));
        }
        let selection = app.market.selection.as_ref()?;
        let rank_index = SendMessageW(GetDlgItem(window, MARKET_RANK), CB_GETCURSEL, 0, 0);
        let subtype_index = SendMessageW(GetDlgItem(window, MARKET_SUBTYPE), CB_GETCURSEL, 0, 0);
        let rank = selection.ranks.and_then(|_| u16::try_from(rank_index - 1).ok());
        let subtype = selection.subtypes.get((subtype_index - 1) as usize).cloned();
        Some(market_view::Request::FilteredOffers(
            selection.slug.clone(),
            wfhelper_rust::market::OfferFilters { rank, subtype },
        ))
    });
    if let Some(request) = request {
        request_market(window, request);
    }
}

unsafe fn sync_market_filters(window: HWND) {
    APP.with(|app| {
        let app = app.borrow();
        let rank = GetDlgItem(window, MARKET_RANK);
        let subtype = GetDlgItem(window, MARKET_SUBTYPE);
        SendMessageW(rank, CB_RESETCONTENT, 0, 0);
        SendMessageW(subtype, CB_RESETCONTENT, 0, 0);
        let Some(selection) = &app.market.selection else { return; };
        SendMessageW(rank, CB_ADDSTRING, 0, wide("Tous les rangs").as_ptr() as isize);
        if let Some(max) = selection.ranks {
            for value in 0..=max {
                let text = wide(&format!("Rang {value}"));
                SendMessageW(rank, CB_ADDSTRING, 0, text.as_ptr() as isize);
            }
        }
        let rank_index = selection.filters.rank.map_or(0, |value| usize::from(value) + 1);
        SendMessageW(rank, CB_SETCURSEL, rank_index, 0);
        SendMessageW(subtype, CB_ADDSTRING, 0, wide("Toutes les variantes").as_ptr() as isize);
        for value in &selection.subtypes {
            let text = wide(market_view::subtype_name(value));
            SendMessageW(subtype, CB_ADDSTRING, 0, text.as_ptr() as isize);
        }
        let subtype_index = selection.subtypes.iter()
            .position(|value| Some(value) == selection.filters.subtype.as_ref())
            .map_or(0, |index| index + 1);
        SendMessageW(subtype, CB_SETCURSEL, subtype_index, 0);
    });
}
unsafe fn child(window: HWND, id: i32, class: &str, text: &str, style: u32) -> HWND {
    let control = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        0,
        0,
        0,
        0,
        window,
        id as _,
        GetModuleHandleW(null()),
        null(),
    );
    if !control.is_null() {
        SendMessageW(
            control,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as usize,
            0,
        );
    }
    control
}

unsafe extern "system" fn messages(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            for (id, class, text, style) in [
                (
                    OPEN,
                    "BUTTON",
                    "Ouvrir un inventaire…",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    CATALOG,
                    "BUTTON",
                    "Charger les recettes…",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (HEADING, "STATIC", View::Dashboard.title(), 0),
                (BRAND, "STATIC", "WFHELPER RUST", 0),
                (MARKET_SEARCH, "BUTTON", "Rechercher", WS_TABSTOP | BS_OWNERDRAW as u32),
                (MARKET_OFFERS, "BUTTON", "Voir les offres", WS_TABSTOP | BS_OWNERDRAW as u32),
                (MARKET_ITEM, "BUTTON", "Offres du marché", WS_TABSTOP | BS_OWNERDRAW as u32),
                (RELIC_LOAD, "BUTTON", "Charger les tables", WS_TABSTOP | BS_OWNERDRAW as u32),
                (RELIC_REWARDS, "BUTTON", "Récompenses", WS_TABSTOP | BS_OWNERDRAW as u32),
                (RELIC_ERA, "COMBOBOX", "", WS_TABSTOP | CBS_DROPDOWNLIST as u32),
                (RELIC_SQUAD, "COMBOBOX", "", WS_TABSTOP | CBS_DROPDOWNLIST as u32),
                (PREVIEW_OVERLAY, "BUTTON", "Aperçu de l’overlay", WS_TABSTOP | BS_OWNERDRAW as u32),
                (ENABLE_OVERLAY_HOTKEY, "BUTTON", "Activer Ctrl + Alt + T", WS_TABSTOP | BS_OWNERDRAW as u32),
                (MARKET_RANK, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32),
                (MARKET_SUBTYPE, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32),
                (
                    HISTORY,
                    "BUTTON",
                    "Ouvrir l’historique…",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (HISTORY_INFO, "STATIC", "", 0),
                (DETAIL_TITLE, "STATIC", "Détails de la sélection", 0),
                (DETAIL_LINE, "STATIC", "", 0),
                (CARD_PAGE, "STATIC", "", 0),
                (
                    CARD_ICONS,
                    "BUTTON",
                    "Charger les icônes",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    DETAILS,
                    "BUTTON",
                    "Composants…",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    CARD_TOGGLE,
                    "BUTTON",
                    "Cartes",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    CARD_PREV,
                    "BUTTON",
                    "Précédent",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    CARD_NEXT,
                    "BUTTON",
                    "Suivant",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (DETAIL_IMAGE, "STATIC", "", 0x000D),
                (
                    SHOW_ICON,
                    "BUTTON",
                    "Icône Browse.wf",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    ITEM_CATALOG,
                    "BUTTON",
                    "Catalogue WFCD…",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (COL_ONE, "STATIC", "", 0),
                (COL_ONE + 1, "STATIC", "", 0),
                (COL_ONE + 2, "STATIC", "", 0),
                (
                    COLLECTION,
                    "BUTTON",
                    "Collection",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    ROADMAP,
                    "BUTTON",
                    "Feuille de route",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    INCARNONS,
                    "BUTTON",
                    "Incarnon",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    UPDATE_WORLD,
                    "BUTTON",
                    "Actualiser le monde",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    EXPORT,
                    "BUTTON",
                    "Exporter en JSON…",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    ADD_GOAL,
                    "BUTTON",
                    "Ajouter 1 fabrication",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    REMOVE_GOAL,
                    "BUTTON",
                    "Retirer 1 fabrication",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                ),
                (
                    CATEGORY,
                    "COMBOBOX",
                    "",
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                ),
                (SORT, "COMBOBOX", "", WS_TABSTOP | CBS_DROPDOWNLIST as u32),
                (
                    QUERY,
                    "EDIT",
                    "",
                    WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                ),
                (SOURCE, "STATIC", "", 0),
                (
                    LIST,
                    "LISTBOX",
                    "",
                    WS_BORDER
                        | WS_TABSTOP
                        | WS_VSCROLL
                        | LBS_NOTIFY as u32
                        | LBS_USETABSTOPS as u32
                        | LBS_NOINTEGRALHEIGHT as u32
                        | LBS_HASSTRINGS as u32,
                ),
                (STATUS, "STATIC", "", 0),
            ] {
                if child(window, id, class, text, style).is_null() {
                    return -1;
                }
            }
            for (id, values) in [
                (RELIC_ERA, relics::ERAS.as_slice()),
                (RELIC_SQUAD, ["Solo", "2 joueurs", "3 joueurs", "4 joueurs"].as_slice()),
            ] {
                let control = GetDlgItem(window, id);
                for value in values {
                    SendMessageW(control, CB_ADDSTRING, 0, wide(value).as_ptr() as isize);
                }
                SendMessageW(control, CB_SETCURSEL, 0, 0);
            }
            for index in 0..PAGE_SIZE {
                if child(
                    window,
                    CARD_FIRST + index as i32,
                    "BUTTON",
                    "",
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                )
                .is_null()
                {
                    return -1;
                }
            }
            let cue = wide("Rechercher un objet ou une catégorie");
            SendMessageW(GetDlgItem(window, QUERY), 0x1501, 0, cue.as_ptr() as isize);
            let category = GetDlgItem(window, CATEGORY);
            for (name, _) in INVENTORY_FILTERS {
                SendMessageW(category, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
            }
            SendMessageW(category, CB_SETCURSEL, 0, 0);
            let sort = GetDlgItem(window, SORT);
            for name in SORTS {
                SendMessageW(sort, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
            }
            SendMessageW(sort, CB_SETCURSEL, 0, 0);
            let stops = [174i32, 267i32];
            SendMessageW(
                GetDlgItem(window, LIST),
                LB_SETTABSTOPS,
                stops.len(),
                stops.as_ptr() as isize,
            );
            for (index, view) in View::ALL.into_iter().enumerate() {
                if child(
                    window,
                    NAV + index as i32,
                    "BUTTON",
                    view.title(),
                    WS_TABSTOP | BS_OWNERDRAW as u32,
                )
                .is_null()
                {
                    return -1;
                }
            }
            for (id, title) in FOUNDRY_TABS.map(|(id, _, title)| (id, title))
                .into_iter()
                .chain(WIKI_TABS.map(|(id, _, title)| (id, title)))
            {
                if child(window, id, "BUTTON", title, WS_TABSTOP | BS_OWNERDRAW as u32).is_null() {
                    return -1;
                }
            }
            for (role, ids) in [
                (
                    FontRole::Body,
                    &[LIST, QUERY, OPEN, CATALOG, CATEGORY, SORT][..],
                ),
                (FontRole::Heading, &[HEADING][..]),
                (FontRole::Caption, &[BRAND, SOURCE, STATUS][..]),
            ] {
                let font = theme::font(96, role);
                if !font.is_null() {
                    for &id in ids {
                        SendMessageW(GetDlgItem(window, id), WM_SETFONT, font as usize, 1);
                    }
                    if matches!(role, FontRole::Body) {
                        for offset in 0..PAGE_SIZE {
                            SendMessageW(
                                GetDlgItem(window, CARD_FIRST + offset as i32),
                                WM_SETFONT,
                                font as usize,
                                1,
                            );
                        }
                    }
                    APP.with(|app| app.borrow_mut().fonts.push(font));
                }
            }
            SetTimer(window, POLL_FILE, 2000, None);
            start_import(window);
            0
        }
        WM_SIZE => {
            layout(window);
            0
        }
        WM_GETMINMAXINFO => {
            let limits = &mut *(l as *mut MINMAXINFO);
            limits.ptMinTrackSize.x = 760;
            limits.ptMinTrackSize.y = 540;
            0
        }
        WM_ERASEBKGND => {
            let mut r: RECT = zeroed();
            GetClientRect(window, &mut r);
            theme::fill(w as _, &r, Surface::Canvas);
            r.right = 182;
            theme::fill(w as _, &r, Surface::Sidebar);
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let id = GetDlgCtrlID(l as HWND);
            let (surface, ink) = match id {
                BRAND => (Surface::Sidebar, Ink::Accent),
                SOURCE if APP.with(|app| app.borrow().source_warning) => {
                    (Surface::Canvas, Ink::Warning)
                }
                SOURCE | STATUS | HISTORY_INFO | CARD_PAGE => (Surface::Canvas, Ink::Muted),
                DETAIL_TITLE => (Surface::Panel, Ink::Accent),
                DETAIL_LINE => (Surface::Panel, Ink::Primary),
                id if (COL_ONE..COL_ONE + 3).contains(&id) => (Surface::Canvas, Ink::Accent),
                HEADING => (Surface::Canvas, Ink::Primary),
                QUERY | CATEGORY | SORT => (Surface::Field, Ink::Primary),
                _ => (Surface::Panel, Ink::Primary),
            };
            theme::control(w as _, surface, ink) as LRESULT
        }
        WM_DRAWITEM => {
            if l == 0 {
                return 0;
            }
            let item = &*(l as *const DRAWITEMSTRUCT);
            let id = item.CtlID as i32;
            if id == DETAIL_IMAGE {
                draw_detail_image(item);
                return 1;
            }
            if (CARD_FIRST..CARD_FIRST + PAGE_SIZE as i32).contains(&id) {
                let selected = SendMessageW(GetDlgItem(window, LIST), LB_GETCURSEL, 0, 0) as usize;
                APP.with(|app| {
                    let app = app.borrow();
                    let index = app.card_page * PAGE_SIZE + (id - CARD_FIRST) as usize;
                    if app.view == View::Relics {
                        if let Some(group) = app.visible_relics.get(index) {
                            let entry = app.relic_catalog.as_ref().and_then(|catalog| {
                                group.variants.iter().flatten().find_map(|id| catalog.get(id))
                                    .or_else(|| catalog.get(&group.other.as_ref()?.0))
                            });
                            theme::relic_card(item, index == selected, group, entry);
                        }
                        return;
                    }
                    let image = card_item(&app, index).and_then(|id| thumbnail(&app, id));
                    theme::item_card(item, index == selected, image.is_some());
                    if let Some(image) = image {
                        let r = RECT {
                            left: item.rcItem.left + 6,
                            right: item.rcItem.left + 60,
                            ..item.rcItem
                        };
                        draw_thumbnail(item.hDC, &r, image);
                    }
                });
                return 1;
            }
            let active = APP.with(|app| {
                let view = app.borrow().view;
                match id {
                    COLLECTION => view == View::Mastery,
                    ROADMAP => view == View::Roadmap,
                    INCARNONS => view == View::Incarnon,
                    _ => {
                        FOUNDRY_TABS.iter().any(|&(tab, value, _)| id == tab && view == value)
                            || WIKI_TABS.iter().any(|&(tab, mode, _)| {
                                id == tab && app.borrow().wiki_mode.unwrap_or(drops::SearchMode::Item) == mode
                            })
                            || View::ALL.get((id - NAV) as usize).is_some_and(|nav| {
                                *nav == view || (*nav == View::Mastery && view.is_mastery())
                                    || (*nav == View::Foundry && view.is_foundry())
                            })
                    }
                }
            });
            theme::navigation_button(item, active, 96);
            1
        }
        WM_COMMAND => {
            match ((w & 0xffff) as i32, (w >> 16) as u32) {
                (RELIC_LOAD, BN_CLICKED) => load_relic_catalog(window),
                (RELIC_REWARDS, BN_CLICKED) => show_relic_rewards(window),
                (id @ (RELIC_ERA | RELIC_SQUAD), CBN_SELCHANGE) => {
                    let index = SendMessageW(GetDlgItem(window, id), CB_GETCURSEL, 0, 0);
                    if index >= 0 {
                        APP.with(|app| {
                            let mut app = app.borrow_mut();
                            if id == RELIC_ERA {
                                app.relic_era = index as usize;
                            } else {
                                app.relic_squad = index as usize;
                            }
                        });
                        if id == RELIC_ERA {
                            draw_inventory(window);
                        }
                    }
                }
                (PREVIEW_OVERLAY, BN_CLICKED) => toggle_overlay(window, false),
                (ENABLE_OVERLAY_HOTKEY, BN_CLICKED) => {
                    let active = APP.with(|app| app.borrow().overlay_hotkey);
                    if active {
                        UnregisterHotKey(window, OVERLAY_HOTKEY);
                        APP.with(|app| {
                            let mut app = app.borrow_mut();
                            app.overlay_hotkey = false;
                            if app.overlay_target.take().is_some() {
                                if let Some(overlay) = &app.overlay {
                                    overlay.hide();
                                }
                            }
                        });
                        KillTimer(window, POLL_OVERLAY);
                        label(window, ENABLE_OVERLAY_HOTKEY, "Activer Ctrl + Alt + T");
                        draw_inventory(window);
                        label(window, STATUS, "Raccourci désactivé.");
                    } else if RegisterHotKey(window, OVERLAY_HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(VK_T)) != 0 {
                        APP.with(|app| app.borrow_mut().overlay_hotkey = true);
                        label(window, ENABLE_OVERLAY_HOTKEY, "Désactiver Ctrl + Alt + T");
                        draw_inventory(window);
                        label(window, STATUS, "Raccourci actif pour cette session.");
                    } else {
                        label(window, STATUS, "Windows n’a pas pu réserver le raccourci.");
                    }
                }
                (MARKET_SEARCH, BN_CLICKED) => {
                    let edit = GetDlgItem(window, QUERY);
                    let mut query = vec![0; GetWindowTextLengthW(edit) as usize + 1];
                    let len = GetWindowTextW(edit, query.as_mut_ptr(), query.len() as i32);
                    let query = String::from_utf16_lossy(&query[..len as usize]);
                    if query.trim().is_empty() {
                        label(window, HISTORY_INFO, "Saisis le nom d’un objet échangeable.");
                    } else {
                        request_market(window, market_view::Request::Search(query));
                    }
                }
                (MARKET_OFFERS, BN_CLICKED) => open_market_offers(window),
                (MARKET_ITEM, BN_CLICKED) => {
                    selected_detail(window);
                    let item = APP.with(|app| app.borrow().selected_item.clone());
                    if let Some(item) = item {
                        select_view(window, View::Market);
                        request_market(window, market_view::Request::InventoryItem(item));
                    } else {
                        label(window, STATUS, "Sélectionne d’abord un objet.");
                    }
                }
                (OPEN, BN_CLICKED) => {
                    if let Some(path) = pick_json(window, false) {
                        APP.with(|app| app.borrow_mut().path = Some(path));
                        label(window, SOURCE, "Lecture de l’inventaire…");
                        start_import(window);
                    }
                }
                (QUERY, EN_CHANGE) => {
                    if APP.with(|app| app.borrow().view != View::Market) {
                        APP.with(|app| app.borrow_mut().card_page = 0);
                        draw_inventory(window);
                    }
                }
                (CARD_TOGGLE, BN_CLICKED) => {
                    APP.with(|app| {
                        let mut app = app.borrow_mut();
                        app.card_view = !app.card_view;
                        app.card_page = 0;
                    });
                    layout(window);
                }
                (CARD_ICONS, BN_CLICKED) => {
                    let enabled = APP.with(|app| {
                        let mut app = app.borrow_mut();
                        app.card_icons = !app.card_icons;
                        if app.card_icons {
                            app.thumbnails.retain(|(_, image)| image.is_some());
                        }
                        app.card_icons
                    });
                    label(
                        window,
                        CARD_ICONS,
                        if enabled {
                            "Suspendre le chargement"
                        } else {
                            "Charger les icônes"
                        },
                    );
                    paint_cards(window);
                }
                (id @ (CARD_PREV | CARD_NEXT), BN_CLICKED) => {
                    APP.with(|app| {
                        let mut app = app.borrow_mut();
                        app.card_page = if id == CARD_NEXT {
                            app.card_page + 1
                        } else {
                            app.card_page.saturating_sub(1)
                        };
                    });
                    paint_cards(window);
                }
                (EXPORT, BN_CLICKED) => export_inventory(window),
                (SHOW_ICON, BN_CLICKED) => load_icon(window),
                (DETAILS, BN_CLICKED) => recipe_details(window),
                (ITEM_CATALOG, BN_CLICKED) => {
                    if let Some(path) = pick_json(window, false) {
                        match wfhelper_rust::items::ItemCatalog::load(&path) {
                            Ok(catalog) => {
                                let count = catalog.len();
                                APP.with(|app| app.borrow_mut().item_catalog = Some(catalog));
                                draw_inventory(window);
                                label(
                                    window,
                                    STATUS,
                                    &format!("Catalogue WFCD chargé · {count} objets"),
                                );
                            }
                            Err(error) => {
                                let text = wide(&error.to_string());
                                MessageBoxW(
                                    window,
                                    text.as_ptr(),
                                    wide("Catalogue WFCD").as_ptr(),
                                    MB_OK | MB_ICONWARNING,
                                );
                            }
                        }
                    }
                }
                (UPDATE_WORLD, BN_CLICKED) => {
                    if APP.with(|app| app.borrow().view == View::Wiki) {
                        update_wiki(window);
                    } else {
                        update_world(window);
                    }
                }
                (HISTORY, BN_CLICKED) => {
                    if let Some(path) = pick_json(window, false) {
                        let trades = APP.with(|app| app.borrow().view == View::Trades);
                        let result = if trades {
                            wfhelper_rust::trade_history::load_json(&path)
                                .map_err(|error| error.to_string())
                                .map(|history| {
                                    APP.with(|app| app.borrow_mut().trade_history = Some(history))
                                })
                        } else {
                            read_json(&path)
                                .and_then(|value| wfhelper_rust::stats::parse(&value))
                                .map(|history| {
                                    APP.with(|app| app.borrow_mut().stats = Some(history))
                                })
                        };
                        match result {
                            Ok(()) => {
                                draw_inventory(window);
                            }
                            Err(error) => {
                                MessageBoxW(
                                    window,
                                    wide(&error).as_ptr(),
                                    wide("Ouvrir l’historique").as_ptr(),
                                    MB_OK | MB_ICONWARNING,
                                );
                            }
                        }
                    }
                }
                (ADD_GOAL, BN_CLICKED) => edit_goal(window, true),
                (REMOVE_GOAL, BN_CLICKED) => edit_goal(window, false),
                (id @ (CATEGORY | SORT), CBN_SELCHANGE) => {
                    let index = SendMessageW(GetDlgItem(window, id), CB_GETCURSEL, 0, 0);
                    APP.with(|app| {
                        let mut app = app.borrow_mut();
                        match id {
                            CATEGORY if (0..INVENTORY_FILTERS.len() as isize).contains(&index) => {
                                app.category = index as usize
                            }
                            SORT if (0..SORTS.len() as isize).contains(&index) => {
                                app.sort = index as usize
                            }
                            _ => {}
                        }
                    });
                    draw_inventory(window);
                }
                (CATALOG, BN_CLICKED) => {
                    if let Some(path) = pick_json(window, false) {
                        match read_recipes(&path) {
                            Ok(book) => {
                                APP.with(|app| app.borrow_mut().recipes = book);
                                draw_inventory(window);
                                if let Err(error) = goal_file::remember_catalog(&path) {
                                    label(
                                        window,
                                        STATUS,
                                        &format!("Catalogue chargé pour cette session · {error}"),
                                    );
                                }
                            }
                            Err(error) => {
                                MessageBoxW(
                                    window,
                                    wide(&error).as_ptr(),
                                    wide("Catalogue de recettes").as_ptr(),
                                    MB_OK | MB_ICONWARNING,
                                );
                            }
                        }
                    }
                }
                (LIST, LBN_DBLCLK) => {
                    let view = APP.with(|app| app.borrow().view);
                    match view {
                        View::Relics => show_relic_rewards(window),
                        View::Market => open_market_offers(window),
                        _ => recipe_details(window),
                    }
                }
                (LIST, LBN_SELCHANGE) => selected_detail(window),
                (id, BN_CLICKED) => {
                    if (CARD_FIRST..CARD_FIRST + PAGE_SIZE as i32).contains(&id) {
                        select_card(window, (id - CARD_FIRST) as usize);
                        return 0;
                    }
                    if let Some(&(_, mode, _)) = WIKI_TABS.iter().find(|&&(tab, _, _)| tab == id) {
                        APP.with(|app| app.borrow_mut().wiki_mode = Some(mode));
                        for (tab, _, _) in WIKI_TABS {
                            InvalidateRect(GetDlgItem(window, tab), null(), 1);
                        }
                        draw_inventory(window);
                        return 0;
                    }
                    let selected = match id {
                        COLLECTION => Some(View::Mastery),
                        ROADMAP => Some(View::Roadmap),
                        INCARNONS => Some(View::Incarnon),
                        _ => FOUNDRY_TABS.iter().find_map(|&(tab, view, _)| (tab == id).then_some(view))
                            .or_else(|| View::ALL.get((id - NAV) as usize).copied()),
                    };
                    if let Some(view) = selected {
                        select_view(window, view);
                    }
                }
                _ => {}
            }
            0
        }
        WM_TIMER if w == POLL_IMPORT => {
            finish_import(window);
            0
        }
        WM_HOTKEY if w == OVERLAY_HOTKEY as usize => {
            toggle_overlay(window, true);
            0
        }
        WM_TIMER if w == POLL_OVERLAY => {
            let finished = APP.with(|app| {
                let mut app = app.borrow_mut();
                if app.overlay_target.is_some_and(|target| target == GetForegroundWindow() && IsIconic(target) == 0) {
                    return false;
                }
                if app.overlay_target.take().is_some() {
                    if let Some(overlay) = &app.overlay {
                        overlay.hide();
                    }
                }
                true
            });
            if finished {
                KillTimer(window, POLL_OVERLAY);
            }
            0
        }
        WM_TIMER if w == POLL_WORLD => {
            finish_world(window);
            0
        }
        WM_TIMER if w == POLL_ICON => {
            finish_icon(window);
            0
        }
        WM_TIMER if w == POLL_WIKI => {
            finish_wiki(window);
            0
        }
        WM_TIMER if w == POLL_MARKET => {
            if APP.with(|app| app.borrow_mut().market.poll()) {
                KillTimer(window, POLL_MARKET);
                sync_market_filters(window);
                if APP.with(|app| app.borrow().view == View::Market) {
                    layout(window);
                    draw_inventory(window);
                }
            }
            0
        }
        WM_TIMER if w == POLL_RELICS => {
            let completed = APP.with(|app| {
                let mut app = app.borrow_mut();
                let Some(job) = &app.relic_job else { return true; };
                let result = match job.try_recv() {
                    Ok(result) => result,
                    Err(TryRecvError::Empty) => return false,
                    Err(TryRecvError::Disconnected) => Err("Chargement interrompu".into()),
                };
                app.relic_job = None;
                match result {
                    Ok(catalog) => {
                        app.relic_status = format!("WFCD 1.1276.6 · {} variantes · recherche par relique ou récompense", catalog.len());
                        app.relic_catalog = Some(catalog);
                    }
                    Err(error) => app.relic_status = error,
                }
                true
            });
            if completed {
                KillTimer(window, POLL_RELICS);
                if APP.with(|app| app.borrow().view == View::Relics) {
                    draw_inventory(window);
                }
            }
            0
        }
        WM_TIMER if w == POLL_FILE => {
            start_import(window);
            if APP.with(|app| {
                let app = app.borrow();
                app.view == View::Foundry
                    && app
                        .next_deadline
                        .is_some_and(|deadline| deadline <= now_ms())
            }) {
                draw_inventory(window);
            }
            0
        }
        WM_DESTROY => {
            UnregisterHotKey(window, OVERLAY_HOTKEY);
            KillTimer(window, POLL_OVERLAY);
            KillTimer(window, POLL_FILE);
            KillTimer(window, POLL_IMPORT);
            KillTimer(window, POLL_WORLD);
            KillTimer(window, POLL_ICON);
            KillTimer(window, POLL_WIKI);
            KillTimer(window, POLL_MARKET);
            KillTimer(window, POLL_RELICS);
            APP.with(|app| {
                let mut app = app.borrow_mut();
                app.overlay.take();
                for font in app.fonts.drain(..) {
                    DeleteObject(font as _);
                }
            });
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(window, msg, w, l),
    }
}

fn main() {
    let source = std::env::args_os()
        .nth(1)
        .map(|p| Path::new(&p).to_owned())
        .or_else(|| {
            let file = PathBuf::from(std::env::var_os("APPDATA")?)
                .join("WFHelper")
                .join("api-helper")
                .join("inventory.json");
            file.is_file().then_some(file)
        });
    APP.with(|app| {
        let mut app = app.borrow_mut();
        app.path = source;
        if let Some(path) = goal_file::default_path() {
            match goal_file::load(&path) {
                Ok(goals) => app.goals = goals,
                Err(error) => app.goals_error = Some(format!("Objectifs illisibles · {error}")),
            }
        }
        if let Some(book) = goal_file::catalog_path().and_then(|path| read_recipes(&path).ok()) {
            app.recipes = book;
        }
    });
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("WFHelperRustInventory");
        let spec = WNDCLASSW {
            lpfnWndProc: Some(messages),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&spec) == 0 {
            return;
        }
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("WFHelper Rust · Tableau de bord").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            880,
            610,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return;
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
