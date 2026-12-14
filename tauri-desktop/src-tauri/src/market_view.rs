use crate::fetch_bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;
use wfhelper_rust::market::{self, MarketCatalog, MarketItem, OfferFilters, Order};

mod snapshot;
mod statistics;

#[derive(Default)]
pub(crate) struct CatalogCache(Option<Arc<MarketCatalog>>);

const REWARD_QUOTE_TTL: Duration = Duration::from_secs(300);
const MAX_REWARD_QUOTES: usize = 1024;

#[derive(Default)]
pub(crate) struct RewardQuotes(Mutex<BTreeMap<String, (Instant, f64)>>);

#[derive(Serialize)]
pub(crate) struct RecentQuote {
    #[serde(skip)]
    set_slug: Option<String>,
    price: Option<f64>,
    ttl_ms: u64,
    observed_at: i64,
}

impl RewardQuotes {
    fn remember(&self, quotes: &BTreeMap<String, Option<f64>>, now: Instant) {
        let Ok(mut entries) = self.0.lock() else { return };
        entries.retain(|_, (time, _)| now.saturating_duration_since(*time) < REWARD_QUOTE_TTL);
        for (id, price) in quotes {
            if let Some(price) = price.filter(|price| price.is_finite() && *price > 0.0) {
                entries.insert(id.clone(), (now, price));
            } else {
                entries.remove(id);
            }
        }
        while entries.len() > MAX_REWARD_QUOTES {
            let Some(id) = entries.iter().min_by_key(|(_, (time, _))| *time).map(|(id, _)| id.clone()) else { break };
            entries.remove(&id);
        }
    }

    pub(crate) fn price(&self, id: &str, now: Instant) -> Option<f64> {
        let entries = self.0.lock().ok()?;
        let (time, price) = entries.get(id)?;
        (now.saturating_duration_since(*time) < REWARD_QUOTE_TTL).then_some(*price)
    }

}

fn market_fetch(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    static LAST_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last_request = LAST_REQUEST.lock().map_err(|error| error.to_string())?;
        if let Some(last) = *last_request {
            std::thread::sleep(Duration::from_millis(400).saturating_sub(last.elapsed()));
        }
        *last_request = Some(Instant::now());
    }
    fetch_bytes(url, limit)
}

pub(crate) fn catalog(app: &tauri::AppHandle) -> Result<Arc<MarketCatalog>, String> {
    let state = app.state::<Mutex<CatalogCache>>();
    let mut cached = state.lock().map_err(|error| error.to_string())?;
    if let Some(catalog) = &cached.0 {
        return Ok(Arc::clone(catalog));
    }
    let bytes = market_fetch(market::ITEMS_URL, 8 * 1024 * 1024)?;
    let catalog = Arc::new(MarketCatalog::parse(&bytes).map_err(|error| error.to_string())?);
    cached.0 = Some(Arc::clone(&catalog));
    Ok(catalog)
}

#[derive(Serialize)]
pub(crate) struct Item {
    slug: String,
    name: String,
    game_ref: Option<String>,
    max_rank: Option<u16>,
    subtypes: Vec<String>,
}

impl From<&MarketItem> for Item {
    fn from(item: &MarketItem) -> Self {
        Self {
            slug: item.slug.clone(),
            name: item.name.clone(),
            game_ref: item.game_ref.clone(),
            max_rank: item.max_rank,
            subtypes: item.subtypes.clone(),
        }
    }
}

#[derive(Serialize)]
struct Listing {
    platinum: u64,
    quantity: u64,
    per_trade: u64,
    rank: Option<u16>,
    subtype: Option<String>,
    player: Option<String>,
    status: Option<&'static str>,
    amber_stars: Option<u16>,
    cyan_stars: Option<u16>,
}

impl From<Order> for Listing {
    fn from(order: Order) -> Self {
        Self {
            platinum: order.platinum,
            quantity: order.quantity,
            per_trade: order.per_trade,
            rank: order.rank,
            subtype: order.subtype,
            player: order.player,
            status: order.status,
            amber_stars: order.amber_stars,
            cyan_stars: order.cyan_stars,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "by", content = "value", rename_all = "camelCase")]
pub(crate) enum ItemKey {
    Slug(String),
    GameRef(String),
}

#[derive(Serialize)]
pub(crate) struct Offers {
    item: Item,
    buy: Vec<Listing>,
    sell: Vec<Listing>,
}

#[derive(Serialize)]
struct TradeItem {
    slug: String,
    name: String,
    trading_tax: Option<u32>,
    req_mastery_rank: Option<u32>,
    ducats: Option<u32>,
    quantity_in_set: Option<u32>,
}

impl TradeItem {
    fn from_market(raw: &Value) -> Option<Self> {
        let slug = raw["slug"].as_str()?;
        market::item_set_url(slug)?;
        let number = |name| u32::try_from(raw[name].as_u64()?).ok();
        let name = ["fr", "en"]
            .into_iter()
            .filter_map(|language| raw["i18n"][language]["name"].as_str())
            .map(str::trim)
            .find(|name| {
                !name.is_empty() && name.len() <= 240 && !name.chars().any(char::is_control)
            })
            .map(str::to_owned)
            .unwrap_or_else(|| slug.replace('_', " "));
        Some(Self {
            slug: slug.into(),
            name,
            trading_tax: number("tradingTax"),
            req_mastery_rank: number("reqMasteryRank"),
            ducats: number("ducats"),
            quantity_in_set: number("quantityInSet").filter(|quantity| *quantity > 0),
        })
    }
}

#[derive(Serialize)]
pub(crate) struct ItemSet {
    item: TradeItem,
    root: Option<TradeItem>,
    components: Vec<TradeItem>,
    incomplete: bool,
}

fn parse_item_set(bytes: &[u8], slug: &str) -> Result<ItemSet, String> {
    let response: Value =
        serde_json::from_slice(bytes).map_err(|_| "Fiche du Marché illisible.")?;
    if !response["error"].is_null() {
        return Err("Warframe Market a signalé une erreur pour cette fiche.".into());
    }
    let data = &response["data"];
    let unexpected = "Format de fiche du Marché inattendu.";
    let id = data["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or(unexpected)?;
    let items = data["items"]
        .as_array()
        .filter(|items| items.len() <= 128)
        .ok_or(unexpected)?;
    let requested = items
        .iter()
        .find(|row| row["id"].as_str() == Some(id) && row["slug"].as_str() == Some(slug))
        .ok_or(unexpected)?;
    let item = TradeItem::from_market(requested).ok_or(unexpected)?;
    let root_row = items
        .iter()
        .find(|row| row["setRoot"].as_bool() == Some(true));
    let root = root_row.and_then(TradeItem::from_market);
    let expected = requested["setParts"]
        .as_array()
        .or_else(|| root_row.and_then(|row| row["setParts"].as_array()));
    let mut seen = BTreeSet::new();
    let mut incomplete = expected.is_none() && (items.len() > 1 || root_row.is_some());
    let mut components = Vec::new();
    for part in expected.into_iter().flatten() {
        let Some(part_id) = part.as_str().filter(|id| !id.is_empty()) else {
            incomplete = true;
            continue;
        };
        if !seen.insert(part_id) || root_row.is_some_and(|row| row["id"].as_str() == Some(part_id))
        {
            continue;
        }
        let piece = items
            .iter()
            .find(|row| row["id"].as_str() == Some(part_id))
            .and_then(TradeItem::from_market);
        if let Some(piece) = piece {
            components.push(piece);
        } else {
            incomplete = true;
        }
    }
    Ok(ItemSet {
        item,
        root,
        components,
        incomplete,
    })
}

#[tauri::command]
pub(crate) async fn market_item_set(slug: String) -> Result<ItemSet, String> {
    let url = market::item_set_url(&slug).ok_or("Objet du Marché invalide.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = market_fetch(&url, 128 * 1024)?;
        parse_item_set(&bytes, &slug)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn market_search(
    app: tauri::AppHandle,
    query: String,
) -> Result<Vec<Item>, String> {
    if query.trim().is_empty() || query.len() > 480 {
        return Err("Indique un nom d’objet à rechercher.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        Ok(catalog(&app)?
            .search(&query, 50)
            .into_iter()
            .map(Item::from)
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn market_offers(
    app: tauri::AppHandle,
    key: ItemKey,
    rank: Option<u16>,
    subtype: Option<String>,
    full: Option<bool>,
) -> Result<Offers, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = catalog(&app)?;
        let item = match &key {
            ItemKey::Slug(slug) => catalog.by_slug(slug).ok_or("Objet absent du catalogue.")?,
            ItemKey::GameRef(id) => catalog.by_game_ref(id).ok_or(
                "Aucune correspondance unique pour cet objet. Recherche son nom dans le catalogue.",
            )?,
        };
        let filters = OfferFilters { rank, subtype };
        let orders = if full.unwrap_or_default() {
            let url = filters
                .book_url(item)
                .ok_or("Cette variante est absente du catalogue.")?;
            let bytes = market_fetch(&url, market::ORDER_BOOK_MAX_BYTES as u64)?;
            market::parse_order_book(&bytes, &filters)
        } else {
            let url = filters
                .url(item)
                .ok_or("Cette variante est absente du catalogue.")?;
            let bytes = market_fetch(&url, 256 * 1024)?;
            market::parse_contactable_orders(&bytes)
        }
        .map_err(|error| error.to_string())?;
        let listings = |orders: Vec<Order>| {
            orders
                .into_iter()
                .filter(|order| filters.matches(order))
                .map(Listing::from)
                .collect()
        };
        Ok(Offers {
            item: Item::from(item),
            buy: listings(orders.buy),
            sell: listings(orders.sell),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Serialize)]
pub(crate) struct Quotes {
    observed_at: BTreeMap<String, i64>,
    from_snapshot: bool,
    ttl_ms: BTreeMap<String, u64>,
    pub(crate) prices: BTreeMap<String, Option<f64>>,
    pub(crate) ducats: BTreeMap<String, u16>,
    pub(crate) warning: Option<String>,
}

fn relic_snapshot_quotes(
    ids: Vec<String>,
    catalog: Option<&MarketCatalog>,
    snapshot: &BTreeMap<String, RecentQuote>,
    warning: Option<String>,
    library: &crate::Library,
) -> Quotes {
    let mut observed_at = BTreeMap::new();
    let mut prices = BTreeMap::new();
    let mut ducats = BTreeMap::new();
    let mut ttl_ms = BTreeMap::new();
    for id in ids {
        let price = if id == crate::FORMA_BLUEPRINT {
            Some(0.0)
        } else {
            let listing = catalog.and_then(|catalog| catalog.by_game_ref(&id));
            if let Some(value) = part_ducats(library, &id, listing) {
                ducats.insert(id.clone(), value);
            }
            snapshot.get(&id).and_then(|quote| {
                ttl_ms.insert(id.clone(), quote.ttl_ms);
                if quote.price.is_some() {
                    observed_at.insert(id.clone(), quote.observed_at);
                }
                quote.price
            })
        };
        prices.insert(id, price);
    }
    Quotes { prices, ducats, ttl_ms, observed_at, warning, from_snapshot: true }
}

fn min_unit_price(orders: &[Order]) -> Option<f64> {
    orders
        .iter()
        .filter(|order| order.per_trade > 0 && order.quantity >= order.per_trade)
        .map(|order| order.platinum as f64 / order.per_trade as f64)
        .min_by(f64::total_cmp)
}

#[derive(Clone, Serialize)]
pub(crate) struct MarketClosedAverage {
    game_ref: String,
    slug: String,
    average: Option<f64>,
    last_sale_ms: Option<i64>,
    valid_until_ms: i64,
    observed_at: i64,
}

#[derive(Default)]
struct ClosedAverageCache(BTreeMap<String, (i64, i64, MarketClosedAverage)>);

impl ClosedAverageCache {
    fn get(&self, id: &str, now: i64) -> Option<MarketClosedAverage> {
        let (fetched, until, result) = self.0.get(id)?;
        (*fetched..*until).contains(&now).then(|| result.clone())
    }

    fn insert(&mut self, now: i64, until: i64, result: MarketClosedAverage) {
        self.0.retain(|_, (_, expiry, _)| *expiry > now);
        if self.0.len() >= 64 {
            if let Some(oldest) = self.0.iter()
                .min_by_key(|(_, entry)| entry.0)
                .map(|(key, _)| key.clone())
            {
                self.0.remove(&oldest);
            }
        }
        self.0.insert(result.game_ref.clone(), (now, until.min(now.saturating_add(300_000)), result));
    }

    fn recent(&self, now: i64) -> BTreeMap<String, RecentQuote> {
        self.0.iter().filter_map(|(id, (fetched, until, result))| {
            (*fetched..*until).contains(&now).then(|| (id.clone(), RecentQuote {
                set_slug: result.slug.ends_with("_set").then(|| result.slug.clone()),
                price: result.average, ttl_ms: until.saturating_sub(now) as u64, observed_at: *fetched,
            }))
        }).collect()
    }
}

static CLOSED_AVERAGES: std::sync::LazyLock<Mutex<ClosedAverageCache>> =
    std::sync::LazyLock::new(|| Mutex::new(ClosedAverageCache::default()));

fn cached_closed_averages() -> BTreeMap<String, RecentQuote> {
    let Ok(now) = unix_now_ms() else { return BTreeMap::new() };
    CLOSED_AVERAGES.lock().map(|cache| cache.recent(now)).unwrap_or_default()
}

pub(crate) fn roadmap_prices(app: &tauri::AppHandle) -> (BTreeMap<String, RecentQuote>, Option<String>) {
    let (mut prices, warning) = snapshot::current(app);
    for (id, direct) in cached_closed_averages() {
        if prices.get(&id).is_none_or(|bulk| bulk.observed_at <= direct.observed_at) {
            prices.insert(id, direct);
        }
    }
    (prices, warning)
}

#[derive(Serialize)]
pub(crate) struct InventoryEstimate {
    #[serde(skip_serializing_if = "Option::is_none")]
    observed_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slug: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    subtypes: Vec<String>,
    prime_part: bool,
    platinum: Option<f64>,
    ducats: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_rank: Option<u16>,
    ttl_ms: u64,
}

fn part_ducats(library: &crate::Library, id: &str, listing: Option<&MarketItem>) -> Option<u16> {
    library.components.get(id).and_then(|(_, n)| *n)
        .and_then(|n| u16::try_from(n).ok()).filter(|n| *n > 0)
        .or_else(|| listing.and_then(|item| item.ducats).filter(|n| *n > 0))
}

fn inventory_estimates(
    ids: impl IntoIterator<Item = String>,
    quotes: &BTreeMap<String, RecentQuote>,
    catalog: Option<&MarketCatalog>,
    library: &crate::Library,
) -> BTreeMap<String, InventoryEstimate> {
    ids.into_iter().filter_map(|id| {
        let listing = catalog.and_then(|catalog| catalog.by_game_ref(&id))
            .filter(|item| item.slug != "vendor_relic" && !item.slug.ends_with("_scene") && !item.slug.ends_with("_set"));
        let quote = quotes.get(&id);
        let prime_part = crate::inventory_sets::is_prime_part(&id);
        // Only value the tradable part, never the crafted item or its full set.
        let local_ducats = if prime_part { part_ducats(library, &id, listing) } else { None };
        if local_ducats.is_none() && listing.is_none() && (catalog.is_some() || !prime_part || quote.is_none()) {
            return None;
        }
        // A base listing does not identify a ranked or refined inventory stack.
        let quote = quote.filter(|_| (listing.is_some() || catalog.is_none()) && listing.is_none_or(|item| item.max_rank.is_none() && item.subtypes.is_empty()));
        Some((id, InventoryEstimate {
            slug: listing.map(|item| item.slug.clone()),
            subtypes: listing.map(|item| item.subtypes.clone()).unwrap_or_default(),
            prime_part,
            platinum: quote.and_then(|quote| quote.price),
            ducats: local_ducats.or_else(|| listing.and_then(|item| item.ducats).filter(|n| *n > 0)),
            max_rank: listing.and_then(|item| item.max_rank),
            ttl_ms: quote.map_or(0, |quote| quote.ttl_ms),
            observed_at: quote.map(|quote| quote.observed_at),
        }))
    }).collect()
}

// A set listing shares its gameRef with the built equipment. Only virtual
// rows may consume it, and only if its exact listing is known.
fn set_estimate(id: &str, quotes: &BTreeMap<String, RecentQuote>, catalog: Option<&MarketCatalog>) -> Option<InventoryEstimate> {
    let quote = quotes.get(id);
    let slug = match catalog {
        Some(market) => market.by_game_ref(id)?.slug.as_str(),
        None => quote?.set_slug.as_deref()?,
    };
    if !slug.ends_with("_set") || market::item_page_url(slug).is_none() {
        return None;
    }
    let quote = quote.filter(|entry| entry.set_slug.as_deref().is_none_or(|s| s == slug));
    Some(InventoryEstimate {
        slug: Some(slug.to_owned()), subtypes: Vec::new(), max_rank: None,
        prime_part: false, ducats: None,
        platinum: quote.and_then(|entry| entry.price),
        ttl_ms: quote.map_or(0, |entry| entry.ttl_ms),
        observed_at: quote.map(|entry| entry.observed_at),
    })
}

#[derive(Serialize, Default)]
pub(crate) struct InventoryEstimates {
    catalog_ready: bool,
    items: BTreeMap<String, InventoryEstimate>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    ranks: BTreeMap<String, BTreeMap<u16, RecentQuote>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    references: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    art: BTreeMap<String, RewardArt>,
    warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stocks: Option<Vec<InventoryMarketStock>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mod_ranks: Option<crate::inventory_mod_ranks::ByCategory>,
}

#[derive(Serialize)]
struct RewardArt {
    image: Option<String>,
    fallback_image: Option<String>,
}

fn reward_art(ids: &BTreeSet<String>) -> BTreeMap<String, RewardArt> {
    ids.iter().filter_map(|id| {
        let item = crate::item_catalog::presentation(id);
        (item.image.is_some() || item.fallback_image.is_some()).then(|| {
            (id.clone(), RewardArt { image: item.image, fallback_image: item.fallback_image })
        })
    }).collect()
}

#[derive(Serialize)]
struct InventoryMarketStock {
    category: String,
    id: String,
    quantity: String,
}

fn cached_references(slugs: Vec<String>, catalog: Option<&MarketCatalog>) -> BTreeMap<String, String> {
    let Some(catalog) = catalog else { return BTreeMap::new() };
    slugs.into_iter().filter_map(|slug| {
        let id = catalog.by_slug(&slug)?.game_ref.as_ref()?;
        (id.starts_with("/Lotus/") && catalog.by_game_ref(id).is_some())
            .then(|| (slug, id.clone()))
    }).collect()
}

#[tauri::command]
pub(crate) async fn inventory_market_values(
    app: tauri::AppHandle,
    refresh: bool,
    include_stock: Option<bool>,
    hide_pending: Option<bool>,
    item_ids: Option<Vec<String>>,
    item_slugs: Option<Vec<String>>,
) -> Result<InventoryEstimates, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Historical mission loot may already have been traded. Targeted requests
        // use the shared cache without reading or fabricating an inventory stack.
        let targeted = item_ids.is_some() || item_slugs.is_some();
        let (stock, mod_ranks, inventory_warning) = if targeted {
            if refresh || include_stock == Some(true) {
                return Err("La consultation ciblée utilise uniquement le cache.".to_owned());
            }
            (Vec::new(), None, None)
        } else {
            let state = app.state::<Mutex<crate::Library>>();
            let mut library = state.lock().map_err(|error| error.to_string())?;
            let warning = if include_stock == Some(true) {
                crate::refresh_inventory(&mut library).err()
                    .map(|error| format!("Inventaire local indisponible · {error}"))
            } else {
                None
            };
            let pending = crate::pending_for_display(&mut library, include_stock == Some(true) && hide_pending.unwrap_or(true));
            let stock = crate::available_stacks(&library.inventory, &pending)
                .map(|(category, id, amount)| (category.to_owned(), id.to_owned(), amount))
                .collect::<Vec<_>>();
            // Project the same revision under one lock, only for stock consumers.
            let mod_ranks = if include_stock == Some(true) {
                crate::inventory_mod_ranks::project(&library.inventory)
            } else {
                None
            };
            (stock, mod_ranks, warning)
        };
        let state = app.state::<Mutex<CatalogCache>>();
        let mut references = BTreeMap::new();
        let mut ids = if targeted {
            let requested = item_ids.unwrap_or_default();
            let slugs = item_slugs.unwrap_or_default();
            if requested.len() + slugs.len() > 1000 {
                return Err("Trop de récompenses demandées.".to_owned());
            }
            if !slugs.is_empty() {
                let catalog = state.lock().ok().and_then(|state| state.0.clone());
                references = cached_references(slugs, catalog.as_deref());
            }
            requested.into_iter().filter(|id| id.starts_with("/Lotus/")
                && id.len() <= 500 && !id.chars().any(char::is_control))
                .chain(references.values().cloned()).collect::<BTreeSet<_>>()
        } else {
            stock.iter().map(|(_, id, _)| id.clone()).collect()
        };
        if ids.is_empty() {
            return Ok(InventoryEstimates {
                catalog_ready: state.lock().is_ok_and(|cache| cache.0.is_some()),
                stocks: include_stock.filter(|enabled| *enabled).map(|_| Vec::new()),
                warning: inventory_warning,
                ..InventoryEstimates::default()
            });
        }
        let catalog_warning = if refresh {
            // One shared catalogue and one shared price snapshot, even after a warm restart.
            let result = catalog(&app);
            if result.is_ok() {
                refresh_bulk_prices(&app);
            }
            result.err().map(|error| format!("Catalogue du Marché indisponible · {error}"))
        } else {
            None
        };
        let (quotes, warning) = roadmap_prices(&app);
        let catalog = state.lock().ok().and_then(|state| state.0.clone());
        let art = if targeted { reward_art(&ids) } else { BTreeMap::new() };
        let ranks = if targeted { BTreeMap::new() } else { snapshot::inventory_ranks(&ids) };
        let mut set_prices = BTreeMap::new();
        if !targeted && include_stock != Some(true) {
            let mut pieces = Vec::new();
            for (root, parts) in crate::inventory_sets::market_sets(&ids) {
                if let Some(estimate) = set_estimate(root, &quotes, catalog.as_deref()) {
                    set_prices.insert(format!("set:{root}"), estimate);
                }
                pieces.extend(parts.iter().map(|(id, _)| (*id).to_owned()));
            }
            ids.extend(pieces);
        }
        let mut items = {
            let state = app.state::<Mutex<crate::Library>>();
            let library = state.lock().map_err(|error| error.to_string())?;
            inventory_estimates(ids, &quotes, catalog.as_deref(), &library)
        };
        items.append(&mut set_prices);
        // A warm disk cache can precede the in-memory market catalogue.
        for id in ranks.keys() {
            items.entry(id.clone()).or_insert(InventoryEstimate {
                observed_at: None, slug: None, subtypes: Vec::new(),
                prime_part: false, platinum: None, ducats: None, max_rank: None, ttl_ms: 0,
            });
        }
        let stocks = (include_stock == Some(true)).then(|| stock.into_iter()
            .filter(|(_, id, _)| items.contains_key(id))
            .map(|(category, id, count)| InventoryMarketStock { category, id, quantity: count.to_string() })
            .collect());
        Ok(InventoryEstimates { catalog_ready: catalog.is_some(), items, ranks, stocks, mod_ranks, art, references, warning: inventory_warning.or(catalog_warning).or(warning) })
    }).await.map_err(|error| error.to_string())?
}

pub(crate) fn refresh_bulk_prices(app: &tauri::AppHandle) {
    snapshot::refresh(app, true);
}

#[cfg(windows)]
pub(crate) fn prewarm_bulk_prices(app: tauri::AppHandle) {
    tauri::async_runtime::spawn_blocking(move || snapshot::refresh(&app, false));
}

#[cfg(windows)]
pub(crate) fn bulk_reward_prices(ids: impl IntoIterator<Item = String>) -> BTreeMap<String, f64> {
    snapshot::positive_prices(Some(ids.into_iter().collect()))
}
#[cfg(windows)]
pub(crate) fn bulk_positive_prices() -> BTreeMap<String, f64> {
    snapshot::positive_prices(None)
}
fn unix_now_ms() -> Result<i64, &'static str> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|now| i64::try_from(now.as_millis()).ok())
        .ok_or("Horloge système invalide.")
}

#[tauri::command]
pub(super) async fn market_closed_history(
    app: tauri::AppHandle,
    slug: String,
) -> Result<statistics::ClosedHistory, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = catalog(&app)?;
        let item = catalog.by_slug(&slug).ok_or("Objet absent du catalogue du Marché.")?;
        let payload = fetch_closed_statistics(&item.slug)?;
        Ok(statistics::closed_history(&payload, unix_now_ms()?)?)
    })
    .await.map_err(|error| error.to_string())?
}

fn fetch_closed_statistics(slug: &str) -> Result<Value, String> {
    market::item_page_url(slug).ok_or("Identifiant du Marché invalide.")?;
    let url = format!("https://api.warframe.market/v1/items/{slug}/statistics");
    serde_json::from_slice(&market_fetch(&url, 1024 * 1024)?)
        .map_err(|_| "Statistiques de vente illisibles.".into())
}

#[tauri::command]
pub(crate) async fn market_closed_average(
    app: tauri::AppHandle,
    game_ref: String,
) -> Result<MarketClosedAverage, String> {
    tauri::async_runtime::spawn_blocking(move || load_closed_average(&app, game_ref))
        .await.map_err(|error| error.to_string())?
}

#[derive(Serialize)]
pub(crate) struct WorldMarketPrice {
    slug: String,
    average: Option<f64>,
    game_ref: String,
    blueprint: bool,
}

fn component_listing<'a>(
    catalog: &'a MarketCatalog,
    id: &str,
    recipes: Option<&wfhelper_rust::recipes::RecipeBook>,
) -> Option<&'a MarketItem> {
    let listing = |key: &str| catalog.by_game_ref(key).filter(|item| !item.slug.ends_with("_set"));
    if catalog.contains_game_ref(id) {
        return listing(id);
    }
    let mut candidates = crate::item_catalog::component_blueprints(id, recipes)
        .into_iter().filter(|key| catalog.contains_game_ref(key));
    let first = candidates.next()?;
    if candidates.next().is_some() { return None; }
    listing(first)
}

#[tauri::command]
pub(crate) async fn world_market_price(
    app: tauri::AppHandle,
    game_ref: String,
    component: Option<bool>,
) -> Result<Option<WorldMarketPrice>, String> {
    if !game_ref.starts_with("/Lotus/") || game_ref.len() > 240 || game_ref.chars().any(char::is_control) {
        return Err("Identifiant d’objet Warframe invalide.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let catalog = catalog(&app)?;
        let listing = if component == Some(true) {
            let library = app.state::<Mutex<crate::Library>>();
            let library = library.lock().map_err(|error| error.to_string())?;
            component_listing(&catalog, &game_ref, library.recipes.as_ref())
        } else {
            catalog.by_game_ref(&game_ref)
        };
        let Some(item) = listing else { return Ok(None) };
        let Some(reference) = item.game_ref.as_ref() else { return Ok(None) };
        snapshot::refresh(&app, false);
        let (quotes, _) = snapshot::current(&app);
        let quote = WorldMarketPrice {
            slug: item.slug.clone(),
            average: quotes.get(reference).and_then(|price| price.price),
            game_ref: reference.clone(),
            blueprint: reference != &game_ref,
        };
        Ok(Some(quote))
    }).await.map_err(|error| error.to_string())?
}

fn load_closed_average(app: &tauri::AppHandle, game_ref: String) -> Result<MarketClosedAverage, String> {
    if !game_ref.starts_with("/Lotus/") || game_ref.len() > 240 {
        return Err("Identifiant d’objet Warframe invalide.".into());
    }
    let now_ms = unix_now_ms()?;
    if let Some(cached) = CLOSED_AVERAGES.lock().ok().and_then(|cache| cache.get(&game_ref, now_ms)) {
        return Ok(cached);
    }
    let catalog = catalog(app)?;
    let item = catalog.by_game_ref(&game_ref)
        .ok_or("Correspondance exacte indisponible sur warframe.market.")?;
    let payload = fetch_closed_statistics(&item.slug)?;
    let now_ms = unix_now_ms()?;
    let stats = statistics::closed_average(&payload, now_ms)?;
    let valid_until = stats.as_ref().map_or(i64::MAX, |stats| stats.valid_until_ms);
    let result = MarketClosedAverage {
        game_ref,
        slug: item.slug.clone(),
        average: stats.as_ref().map(|stats| stats.average),
        last_sale_ms: stats.map(|stats| stats.last_sale_ms),
        observed_at: now_ms,
        valid_until_ms: valid_until.min(now_ms.saturating_add(300_000)),
    };
    if let Ok(mut cache) = CLOSED_AVERAGES.lock() {
        cache.insert(now_ms, valid_until, result.clone());
    }
    Ok(result)
}

fn market_item_url(
    slug: Option<&str>,
    game_ref: Option<&str>,
    load_catalog: impl FnOnce() -> Result<Arc<MarketCatalog>, String>,
) -> Result<String, String> {
    let url = match (slug, game_ref) {
        (Some(slug), None) => market::item_page_url(slug),
        (None, Some(id)) if id.starts_with("/Lotus/") && id.len() <= 240 => {
            let catalog = load_catalog().map_err(|error| format!("Catalogue de warframe.market indisponible · {error}"))?;
            let item = catalog.by_game_ref(id)
                .ok_or("Aucune correspondance unique pour cet objet sur warframe.market.")?;
            market::item_page_url(&item.slug)
        }
        (None, Some(_)) => return Err("Identifiant d’objet Warframe invalide.".into()),
        _ => return Err("Indique un seul identifiant pour ouvrir warframe.market.".into()),
    };
    url.ok_or_else(|| "Identifiant du Marché invalide.".into())
}

#[tauri::command]
pub(crate) async fn market_open_item(
    app: tauri::AppHandle,
    slug: Option<String>,
    game_ref: Option<String>,
) -> Result<(), String> {
    let url = tauri::async_runtime::spawn_blocking(move || {
        market_item_url(slug.as_deref(), game_ref.as_deref(), || catalog(&app))
    }).await.map_err(|error| error.to_string())??;
    crate::settings_about::open_in_browser(url).await
}

#[tauri::command]
pub(crate) async fn relic_quotes(
    app: tauri::AppHandle,
    ids: Vec<String>,
) -> Result<Quotes, String> {
    if ids.len() > 16
        || ids
            .iter()
            .any(|id| id.len() > 240 || !id.starts_with("/Lotus/"))
    {
        return Err("Identifiants de récompense invalides.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if snapshot::configured_pilot_url().is_some() {
            snapshot::refresh(&app, true);
            let (quotes, warning) = roadmap_prices(&app);
            let catalog = app
                .state::<Mutex<CatalogCache>>()
                .lock()
                .ok()
                .and_then(|cached| cached.0.clone());
            let state = app.state::<Mutex<crate::Library>>();
            let library = state.lock().map_err(|error| error.to_string())?;
            return Ok(relic_snapshot_quotes(ids, catalog.as_deref(), &quotes, warning, &library));
        }
        let catalog = catalog(&app)?;
        let mut prices = BTreeMap::new();
        let mut ducats = BTreeMap::new();
        let mut warning = None;
        for id in ids {
            if prices.contains_key(&id) {
                continue;
            }
            if id == crate::FORMA_BLUEPRINT {
                prices.insert(id, Some(0.0));
                continue;
            }
            let price = if let Some(item) = catalog.by_game_ref(&id) {
                if let Some(value) = item.ducats {
                    ducats.insert(id.clone(), value);
                }
                let Some(url) = market::top_orders_url(&item.slug, None, None) else {
                    prices.insert(id, None);
                    continue;
                };
                match market_fetch(&url, 256 * 1024).and_then(|bytes| {
                    market::parse_top_orders(&bytes).map_err(|error| error.to_string())
                }) {
                    Ok(orders) => min_unit_price(&orders.sell),
                    Err(error) => {
                        warning = Some(format!("{} · {error}", item.name));
                        break;
                    }
                }
            } else {
                None
            };
            prices.insert(id, price);
        }
        app.state::<RewardQuotes>().remember(&prices, Instant::now());
        Ok(Quotes { prices, ducats, ttl_ms: BTreeMap::new(), observed_at: BTreeMap::new(), warning, from_snapshot: false })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_prices_require_one_exact_listing_and_never_substitute_a_set() {
        let part = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetComponent";
        let catalog = MarketCatalog::parse(br#"{"data":[
            {"slug":"rhino_prime_neuroptics_blueprint","gameRef":"/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint"},
            {"slug":"new_blueprint","gameRef":"/Lotus/NewBp"},
            {"slug":"second_blueprint","gameRef":"/Lotus/AltBp"},
            {"slug":"direct_part","gameRef":"/Lotus/Direct"},
            {"slug":"lex_prime_set","gameRef":"/Lotus/Lex"},
            {"slug":"first","gameRef":"/Lotus/Conflict"},
            {"slug":"second","gameRef":"/Lotus/Conflict"}
        ]}"#).unwrap();
        assert_eq!(component_listing(&catalog, part, None).unwrap().slug, "rhino_prime_neuroptics_blueprint");
        let reassigned = wfhelper_rust::recipes::parse_recipe_export(&serde_json::json!({
            "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint": {
                "resultType": "/Lotus/Other", "ingredients": []
            }
        })).unwrap();
        assert!(component_listing(&catalog, part, Some(&reassigned)).is_none());
        let mut book = wfhelper_rust::recipes::parse_recipe_export(&serde_json::json!({
            "/Lotus/NewBp": {"resultType":part,"ingredients":[]},
            "/Lotus/AltBp": {"resultType":"/Lotus/Other","ingredients":[]}
        })).unwrap();
        assert_eq!(component_listing(&catalog, part, Some(&book)).unwrap().slug, "new_blueprint");
        book.get_mut("/Lotus/AltBp").unwrap().product = part.into();
        assert!(component_listing(&catalog, part, Some(&book)).is_none());
        for id in ["/Lotus/Direct", "/Lotus/Lex", "/Lotus/Conflict"] {
            book.get_mut("/Lotus/NewBp").unwrap().product = id.into();
            let result = component_listing(&catalog, id, Some(&book));
            assert_eq!(result.map(|row| row.slug.as_str()), (id == "/Lotus/Direct").then_some("direct_part"));
        }
    }

    #[test]
    fn relic_pilot_keeps_missing_prices_unknown_and_uses_exact_ids() {
        let part = "/Lotus/Relic/Part";
        let unknown = "/Lotus/Relic/Unknown";
        let catalog = MarketCatalog::parse(format!(r#"{{"data":[
            {{"slug":"fixture_part","gameRef":"{part}","ducats":45}},
            {{"slug":"fixture_unknown","gameRef":"{unknown}","ducats":15}}
        ]}}"#).as_bytes()).unwrap();
        let snapshot = BTreeMap::from([(part.to_owned(), RecentQuote {
            set_slug: None, price: Some(17.5), observed_at: 4, ttl_ms: 10,
        })]);
        let result = relic_snapshot_quotes(
            [part, unknown, crate::FORMA_BLUEPRINT].map(str::to_owned).to_vec(),
            Some(&catalog), &snapshot, Some("Cache local".into()), &crate::Library::default(),
        );
        assert!(result.from_snapshot);
        assert_eq!(result.observed_at[part], 4);
        assert_eq!(result.ttl_ms.get(part), Some(&10));
        assert!(!result.ttl_ms.contains_key(unknown));
        assert_eq!(result.prices[part], Some(17.5));
        assert_eq!(result.prices[unknown], None);
        assert_eq!(result.prices[crate::FORMA_BLUEPRINT], Some(0.0));
        assert_eq!(result.ducats[unknown], 15);
        assert_eq!(result.warning.as_deref(), Some("Cache local"));
        let mut library = crate::Library::default();
        library.components.insert(part.into(), (None, Some(100)));
        let offline = relic_snapshot_quotes(vec![part.to_owned()], None, &snapshot, None, &library);
        assert_eq!(offline.prices[part], Some(17.5));
        assert_eq!(offline.ducats[part], 100);
    }

    #[test]
    fn archived_trade_slugs_only_resolve_unique_cached_references() {
        let catalog = MarketCatalog::parse(br#"{"data":[
            {"slug":"prime_a","gameRef":"/Lotus/A"},
            {"slug":"shared","gameRef":"/Lotus/B"},
            {"slug":"shared_variant","gameRef":"/Lotus/B"}
        ]}"#).unwrap();
        let keys = vec!["prime_a".into(), "shared".into(), "prime".into()];
        assert!(cached_references(keys.clone(), None).is_empty());
        assert_eq!(cached_references(keys, Some(&catalog)), BTreeMap::from([("prime_a".into(), "/Lotus/A".into())]));
    }

    #[test]
    fn archived_loot_can_have_art_without_a_price_or_inventory() {
        let id = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint";
        let ids = BTreeSet::from([id.to_owned(), "/Lotus/UnknownFixture".to_owned()]);
        let art = reward_art(&ids);
        assert_eq!(art.len(), 1);
        assert!(art[id].fallback_image.as_deref().is_some_and(|url| url.ends_with("GenericWarframePrimeHelmet.png")));
        assert!(inventory_estimates(ids, &BTreeMap::new(), None, &crate::Library::default()).is_empty());
    }

    #[test]
    fn inventory_estimates_use_exact_catalog_ids_and_keep_ranked_prices_unknown() {
        let prime = "/Lotus/Types/Recipes/WarframeRecipes/RhinoPrimeHelmetBlueprint";
        let catalog = MarketCatalog::parse(format!(r#"{{"data":[
            {{"slug":"rhino_prime_neuroptics","gameRef":"{prime}","ducats":45}},
            {{"slug":"native_mod","gameRef":"/Lotus/NativeMod","maxRank":10}},
            {{"slug":"vendor_relic","gameRef":"/Lotus/Unlisted"}},
            {{"slug":"same_set","gameRef":"/Lotus/Set"}},
            {{"slug":"first","gameRef":"/Lotus/Ambiguous"}},
            {{"slug":"second","gameRef":"/Lotus/Ambiguous"}}
        ]}}"#).as_bytes()).unwrap();
        let refs = [prime, "/Lotus/NativeMod", "/Lotus/Unlisted", "/Lotus/Set", "/Lotus/Ambiguous", "/Lotus/SameName"];
        let quotes = refs.into_iter().map(|id| (id.into(), RecentQuote {
            set_slug: None, price: Some(17.5), observed_at: 4, ttl_ms: 20,
        })).collect();
        let values = inventory_estimates(refs.into_iter().map(str::to_owned), &quotes, Some(&catalog), &crate::Library::default());
        assert_eq!(values.len(), 2);
        let set = set_estimate("/Lotus/Set", &quotes, Some(&catalog)).unwrap();
        assert_eq!(set.slug.as_deref(), Some("same_set"));
        assert_eq!((set.platinum, set.observed_at), (Some(17.5), Some(4)));
        assert_eq!(values[prime].observed_at, Some(4));
        assert!(set_estimate(prime, &quotes, Some(&catalog)).is_none());
        assert!(set_estimate("/Lotus/Ambiguous", &quotes, Some(&catalog)).is_none());
        assert!(set_estimate("/Lotus/Set", &quotes, None).is_none());
        assert!(values[prime].prime_part);
        assert_eq!((values[prime].platinum, values[prime].ducats), (Some(17.5), Some(45)));
        assert_eq!(values["/Lotus/NativeMod"].platinum, None);
        assert_eq!(values["/Lotus/NativeMod"].max_rank, Some(10));
        assert_eq!(values["/Lotus/NativeMod"].slug.as_deref(), Some("native_mod"));
        assert_eq!(values[prime].max_rank, None);
        let cold = inventory_estimates(refs.into_iter().map(str::to_owned), &quotes, None, &crate::Library::default());
        assert_eq!(cold.len(), 1);
        assert_eq!(cold[prime].platinum, Some(17.5));

        let mut library = crate::Library::default();
        library.components.insert(prime.into(), (None, Some(100)));
        let local = inventory_estimates([prime.into()], &quotes, Some(&catalog), &library);
        assert_eq!((local[prime].platinum, local[prime].ducats), (Some(17.5), Some(100)));
        let offline = inventory_estimates([prime.into()], &BTreeMap::new(), None, &library);
        assert_eq!((offline[prime].platinum, offline[prime].ducats), (None, Some(100)));
    }

    #[test]
    fn recent_roadmap_quotes_keep_exact_ids_and_the_original_expiry() {
        let mut quotes = ClosedAverageCache::default();
        assert!(quotes.recent(1000).is_empty());
        for (id, price, expiry) in [
            ("/Lotus/Weapon", Some(15.0), 2000),
            ("/Lotus/WeaponPrime", Some(28.0), 3000),
            ("/Lotus/Unpriced", None, 2000),
        ] {
            quotes.insert(1000, expiry, MarketClosedAverage {
                game_ref: id.into(), slug: "fixture".into(), average: price,
                last_sale_ms: Some(999), valid_until_ms: expiry, observed_at: 1_000,
            });
        }
        let report = quotes.recent(1500);
        assert_eq!(report["/Lotus/Weapon"].price, Some(15.0));
        assert_eq!(report["/Lotus/WeaponPrime"].price, Some(28.0));
        assert_eq!(report["/Lotus/Weapon"].ttl_ms, 500);
        assert_eq!(report["/Lotus/Unpriced"].price, None);
        assert!(!quotes.recent(2000).contains_key("/Lotus/Weapon"));
        assert!(quotes.recent(3000).is_empty());
    }

    #[test]
    fn market_open_resolves_exact_id_without_guessing_a_homonym() {
        let fixtures = br#"{"data":[
            {"slug":"rhino_prime_set","gameRef":"/Lotus/RhinoPrime","i18n":{"en":{"name":"Rhino Prime"}}},
            {"slug":"rhino_prime_other","gameRef":"/Lotus/RhinoPrimeOther","i18n":{"en":{"name":"Rhino Prime"}}},
            {"slug":"ambiguous_a","gameRef":"/Lotus/Ambiguous"},
            {"slug":"ambiguous_b","gameRef":"/Lotus/Ambiguous"}
        ]}"#;
        let catalog = MarketCatalog::parse(fixtures).unwrap();
        let lookup = || Ok(Arc::new(MarketCatalog::parse(fixtures).unwrap()));
        assert_eq!(market_item_url(None, Some("/Lotus/RhinoPrime"), lookup).unwrap(),
            "https://warframe.market/items/rhino_prime_set");
        assert!(market_item_url(None, Some("/Lotus/Ambiguous"), || Ok(Arc::new(catalog))).is_err());
        assert!(market_item_url(None, Some("/lotus/RhinoPrime"), lookup).is_err());
        let unused = || panic!("invalid or slug-only requests must not fetch the catalog");
        assert_eq!(market_item_url(Some("known_slug"), None, unused).unwrap(),
            "https://warframe.market/items/known_slug");
        assert!(market_item_url(Some("https://example.test/"), None, unused).is_err());
        assert!(market_item_url(Some("known_slug"), Some("/Lotus/RhinoPrime"), unused).is_err());
        assert!(market_item_url(None, None, unused).is_err());
    }

    #[test]
    fn closed_average_cache_rejects_other_items_and_expires_at_the_window_boundary() {
        let mut cache = ClosedAverageCache::default();
        cache.insert(10_000, 10_010, MarketClosedAverage {
            game_ref: "/Lotus/Items/One".into(),
            slug: "one".into(),
            average: Some(19.0),
            last_sale_ms: Some(9_000),
            valid_until_ms: 10_010,
            observed_at: 10_000,
        });
        let cached = cache.get("/Lotus/Items/One", 10_009).unwrap();
        assert_eq!(cached.average, Some(19.0));
        assert_eq!(cached.slug, "one");
        assert!(cache.get("/Lotus/Items/Other", 10_009).is_none());
        assert!(cache.get("/Lotus/Items/One", 9_999).is_none());
        assert!(cache.get("/Lotus/Items/One", 10_010).is_none());
    }

    #[test]
    fn trading_details_keep_the_requested_member_and_only_documented_components() {
        let response = br#"{"data":{"id":"b","items":[
            {"id":"set","slug":"duo_set","setRoot":true,"tradingTax":7000,"i18n":{"en":{"name":"Duo Set"}}},
            {"id":"a","slug":"duo_part_a","quantityInSet":2,"tradingTax":0},
            {"id":"b","slug":"duo_part_b","setParts":["a","b","missing"],"ducats":15,"reqMasteryRank":8,"tradingTax":2000},
            {"id":"extra","slug":"other_part","quantityInSet":1}
        ]},"error":null}"#;
        let details = parse_item_set(response, "duo_part_b").unwrap();
        assert_eq!(details.item.trading_tax, Some(2000));
        assert_eq!(details.item.ducats, Some(15));
        assert_eq!(details.item.req_mastery_rank, Some(8));
        assert_eq!(details.root.unwrap().trading_tax, Some(7000));
        assert_eq!(details.components.len(), 2);
        assert_eq!(details.components[0].slug, "duo_part_a");
        assert_eq!(details.components[0].quantity_in_set, Some(2));
        assert_eq!(details.components[0].trading_tax, Some(0));
        assert_eq!(details.components[1].quantity_in_set, None);
        assert!(details.incomplete);
        assert!(parse_item_set(response, "duo_part_a").is_err());
        let standalone = parse_item_set(
            br#"{"data":{"id":"a","items":[{"id":"a","slug":"solo"}]}}"#,
            "solo",
        )
        .unwrap();
        assert!(standalone.components.is_empty());
        assert!(standalone.root.is_none());
        assert!(!standalone.incomplete);
    }

    #[test]
    fn overlay_reads_only_a_recent_positive_quote_for_the_exact_reward() {
        let cache = RewardQuotes::default();
        let start = Instant::now();
        cache.remember(&BTreeMap::from([("/Lotus/Fixture".into(), Some(8.5)), (crate::FORMA_BLUEPRINT.into(), Some(0.0))]), start);
        assert_eq!(cache.price("/Lotus/Fixture", start + Duration::from_secs(299)), Some(8.5));
        assert_eq!(cache.price("/Lotus/Fixture", start + REWARD_QUOTE_TTL), None);
        assert_eq!(cache.price("/Lotus/Other/Fixture", start), None);
        assert_eq!(cache.price(crate::FORMA_BLUEPRINT, start), None);
        cache.remember(&BTreeMap::from([("/Lotus/Fixture".into(), None)]), start + Duration::from_secs(1));
        assert_eq!(cache.price("/Lotus/Fixture", start + Duration::from_secs(2)), None);
    }

    #[test]
    fn quote_compares_prices_per_item_and_ignores_unavailable_lots() {
        let order = |platinum, quantity, per_trade| Order {
            platinum,
            quantity,
            per_trade,
            rank: None,
            subtype: None,
            charges: None,
            amber_stars: None,
            cyan_stars: None,
            player: None,
            status: None,
        };
        assert_eq!(
            min_unit_price(&[order(10, 2, 1), order(48, 30, 6), order(1, 1, 6)]),
            Some(8.0)
        );
        assert_eq!(min_unit_price(&[order(1, 1, 6)]), None);
    }
}
