use super::{catalog, unix_now_ms, RecentQuote};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::Mutex,
    time::{Duration, UNIX_EPOCH},
};
use tauri::Manager;
use wfhelper_rust::market::{self, MarketCatalog};

const URL: &str = "https://api.wfhelper.com/v1/snapshot?client=closed-average-v3";
const DEFAULT_PILOT_URL: &str = "https://82.70.239.253/v1/snapshot";
const PRICE_BASIS: &str = "closed-volume-average-48h-v1";
const HOUR_MS: i64 = 3_600_000;
const PRICE_TTL_MS: i64 = 48 * HOUR_MS;
const NO_DATA_TTL_MS: i64 = 12 * HOUR_MS;
const REFRESH_MS: i64 = 2 * HOUR_MS;
const LIMIT: u64 = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 30_000;
const MIN_RETRY_MS: i64 = 60_000;

fn pilot_url(value: &str) -> Option<String> {
    let uri: ureq::http::Uri = value.parse().ok()?;
    let authority = uri.authority()?;
    let scheme = uri.scheme_str()?;
    let allowed_scheme = scheme == "https"
        || (scheme == "http" && authority.host() == "127.0.0.1");
    (allowed_scheme && !authority.as_str().contains('@') && uri.path() == "/v1/snapshot")
        .then(|| uri.to_string())
}

pub(super) fn configured_pilot_url() -> Option<String> {
    select_pilot_url(std::env::var("WFHELPER_PRICE_PILOT_URL").ok().as_deref())
}

fn select_pilot_url(value: Option<&str>) -> Option<String> {
    let value = value.map(str::trim);
    if value == Some("upstream") {
        return None;
    }
    Some(value.and_then(pilot_url).unwrap_or_else(|| DEFAULT_PILOT_URL.to_owned()))
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct PriceEntry {
    timestamp: i64,
    median: Option<f64>,
    status: String,
    #[serde(default)]
    price_basis: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    set_slug: Option<String>,
}

impl PriceEntry {
    fn expires_at(&self, now: i64) -> Option<i64> {
        if self.price_basis != PRICE_BASIS || !(1..=now).contains(&self.timestamp) {
            return None;
        }
        let ttl = match (self.status.as_str(), self.median) {
            ("ok", Some(value)) if value.is_finite() && value > 0.0 => PRICE_TTL_MS,
            ("no_data", None) => NO_DATA_TTL_MS,
            _ => return None,
        };
        let expiry = self.timestamp.saturating_add(ttl);
        (expiry >= now).then_some(expiry)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NetworkSnapshot {
    version: u8,
    generated_at: i64,
    prices: BTreeMap<String, Option<PriceEntry>>,
    meta: BTreeMap<String, serde::de::IgnoredAny>,
    order_summaries: BTreeMap<String, serde::de::IgnoredAny>,
}

#[derive(Deserialize, Serialize)]
struct StoredSnapshot {
    version: u8,
    generated_at: i64,
    checked_at: i64,
    etag: Option<String>,
    prices: BTreeMap<String, PriceEntry>,
}

fn recent_generation(timestamp: i64, now: i64) -> bool {
    (1..=now.saturating_add(5 * 60_000)).contains(&timestamp)
        && timestamp >= now.saturating_sub(30 * 24 * HOUR_MS)
}

fn parse_snapshot(bytes: &[u8], now: i64) -> Result<NetworkSnapshot, String> {
    let source: NetworkSnapshot =
        serde_json::from_slice(bytes).map_err(|_| "Format du snapshot de prix inconnu.")?;
    if source.version != 1
        || !recent_generation(source.generated_at, now)
        || source.prices.len() > MAX_ENTRIES
        || source.meta.len() > MAX_ENTRIES
        || source.order_summaries.len() > MAX_ENTRIES
    {
        return Err("Snapshot de prix incompatible ou trop ancien.".into());
    }
    Ok(source)
}

const RANK_KEY: &str = ":rank-v3:r";

fn project_quotes(
    snapshot: &NetworkSnapshot,
    catalog: &MarketCatalog,
    now: i64,
) -> BTreeMap<String, PriceEntry> {
    snapshot
        .prices
        .iter()
        .filter_map(|(key, row)| {
            let (slug, rank) = match key.split_once(RANK_KEY) {
                Some((slug, raw)) => {
                    let rank = raw.parse::<u16>().ok()?;
                    if raw != rank.to_string() || rank > catalog.by_slug(slug)?.max_rank? {
                        return None;
                    }
                    (slug, Some(rank))
                }
                None => (key.as_str(), None),
            };
            let id = catalog.by_slug(slug)?.game_ref.as_ref()?;
            if catalog.by_game_ref(id)?.slug != slug || market::item_page_url(slug).is_none() {
                return None;
            }
            let entry = row.as_ref()?;
            entry.expires_at(now)?;
            let key = rank.map_or_else(|| id.clone(), |rank| format!("{id}{RANK_KEY}{rank}"));
            let mut projected = entry.clone();
            // Derive this locally from the exact gameRef, never trust an incoming alias.
            projected.set_slug = (rank.is_none() && slug.ends_with("_set")).then(|| slug.to_owned());
            Some((key, projected))
        })
        .collect()
}

// Keep ranked sales out of the flat prices consumed by relics and mastery.
pub(super) fn inventory_ranks(ids: &std::collections::BTreeSet<String>) -> BTreeMap<String, BTreeMap<u16, RecentQuote>> {
    let (Ok(now), Ok(state)) = (unix_now_ms(), CACHE.lock()) else { return BTreeMap::new() };
    let Some(data) = &state.data else { return BTreeMap::new() };
    rank_view(&data.prices, ids, now)
}

fn rank_view(
    prices: &BTreeMap<String, PriceEntry>,
    ids: &std::collections::BTreeSet<String>,
    now: i64,
) -> BTreeMap<String, BTreeMap<u16, RecentQuote>> {
    let mut result = BTreeMap::new();
    for (key, entry) in prices {
        let Some((id, rank)) = key.split_once(RANK_KEY) else { continue };
        let (Ok(rank), Some(expiry), Some(price)) = (rank.parse::<u16>(), entry.expires_at(now), entry.median) else { continue };
        if ids.contains(id) && rank <= 100 {
            result.entry(id.to_owned()).or_insert_with(BTreeMap::new).insert(rank, RecentQuote {
                price: Some(price), ttl_ms: (expiry - now) as u64, observed_at: entry.timestamp, set_slug: None,
            });
        }
    }
    result
}

fn quote_view(prices: &BTreeMap<String, PriceEntry>, now: i64) -> BTreeMap<String, RecentQuote> {
    prices
        .iter()
        .filter_map(|(id, entry)| {
            if id.contains(RANK_KEY) { return None; }
            let expiry = entry.expires_at(now)?;
            Some((
                id.clone(),
                RecentQuote {
                    price: entry.median,
                    ttl_ms: (expiry - now) as u64,
                    observed_at: entry.timestamp,
                    set_slug: entry.set_slug.clone(),
                },
            ))
        })
        .collect()
}

#[derive(Default)]
struct SnapshotCache {
    initialized: bool,
    data: Option<StoredSnapshot>,
    retry_at: i64,
    warning: Option<String>,
}

impl SnapshotCache {
    fn can_refresh(&self, now: i64) -> bool {
        now >= self.retry_at
            && self.data.as_ref().is_none_or(|data| {
                now.saturating_sub(data.checked_at) >= REFRESH_MS
                    || data
                        .prices
                        .values()
                        .all(|entry| entry.expires_at(now).is_none())
            })
    }

    fn fail(&mut self, now: i64, wait_ms: i64, warning: String) {
        self.retry_at = now.saturating_add(wait_ms.max(MIN_RETRY_MS));
        self.warning = Some(warning);
    }

    fn current(&self, now: i64) -> (BTreeMap<String, RecentQuote>, Option<String>) {
        let prices = self
            .data
            .as_ref()
            .map(|data| quote_view(&data.prices, now))
            .unwrap_or_default();
        (prices, self.warning.clone())
    }
}

static CACHE: Mutex<SnapshotCache> = Mutex::new(SnapshotCache {
    initialized: false,
    data: None,
    retry_at: 0,
    warning: None,
});

fn read_cache(path: &Path, now: i64) -> Option<StoredSnapshot> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let mut cached: StoredSnapshot = serde_json::from_slice(&bytes).ok()?;
    if !matches!(cached.version, 1..=3)
        || !recent_generation(cached.generated_at, now)
        || !(1..=now).contains(&cached.checked_at)
        || cached.prices.len() > MAX_ENTRIES
    {
        return None;
    }
    // v1 dropped ranked keys, v2 lacked set identity. Keep offline prices until one full GET.
    if cached.version < 3 {
        cached.etag = None;
        cached.checked_at = 0;
    }
    cached.etag = cached.etag.filter(|tag| usable_etag(tag));
    cached.prices.retain(|id, entry| {
        id.starts_with("/Lotus/") && id.len() <= 768 && entry.expires_at(now).is_some()
    });
    (!cached.prices.is_empty()).then_some(cached)
}

fn usable_etag(value: &str) -> bool {
    value.len() <= 256
        && value.starts_with('"')
        && value.ends_with('"')
        && value.bytes().all(|byte| byte.is_ascii_graphic())
}

fn save_cache(path: &Path, data: &StoredSnapshot) -> Result<(), ()> {
    let parent = path.parent().ok_or(())?;
    fs::create_dir_all(parent).map_err(|_| ())?;
    let nonce = UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
    let staged = parent.join(format!(".market-prices-{}-{nonce}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)
        .map_err(|_| ())?;
    let written = serde_json::to_writer(&mut file, data)
        .map_err(|_| ())
        .and_then(|_| file.flush().and_then(|_| file.sync_all()).map_err(|_| ()));
    drop(file);
    let result = written.and_then(|_| fs::rename(&staged, path).map_err(|_| ()));
    if result.is_err() {
        let _ = fs::remove_file(staged);
    }
    result
}

fn cache_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    let name = configured_pilot_url().map_or_else(
        || "market-public-prices-v1.json".to_owned(),
        |url| {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut hash = DefaultHasher::new();
            url.hash(&mut hash);
            format!("market-pilot-prices-v1-{:016x}.json", hash.finish())
        },
    );
    Some(
        app.path()
            .app_cache_dir()
            .ok()?
            .join(name),
    )
}

fn initialize(state: &mut SnapshotCache, path: Option<&Path>, now: i64) {
    if !state.initialized {
        state.data = path.and_then(|path| read_cache(path, now));
        state.initialized = true;
    }
}

pub(in crate::market_view) fn current(
    app: &tauri::AppHandle,
) -> (BTreeMap<String, RecentQuote>, Option<String>) {
    let (Ok(now), Ok(mut state)) = (unix_now_ms(), CACHE.lock()) else {
        return Default::default();
    };
    initialize(&mut state, cache_path(app).as_deref(), now);
    state.current(now)
}

#[cfg(windows)]
pub(in crate::market_view) fn positive_prices(ids: Option<Vec<String>>) -> BTreeMap<String, f64> {
    let (Ok(now), Ok(state)) = (unix_now_ms(), CACHE.try_lock()) else {
        return BTreeMap::new();
    };
    let Some(cached) = state.data.as_ref() else {
        return BTreeMap::new();
    };
    let price = |(id, entry): (&String, &PriceEntry)| {
        entry.expires_at(now)?;
        if id.contains(RANK_KEY) { return None; }
        entry.median.map(|price| (id.clone(), price))
    };
    if let Some(ids) = ids {
        ids.iter()
            .filter_map(|id| cached.prices.get_key_value(id).and_then(price))
            .collect()
    } else {
        cached.prices.iter().filter_map(price).collect()
    }
}

enum Refresh {
    Updated(StoredSnapshot),
    Unchanged,
}

type SnapshotResponse = ureq::http::Response<ureq::Body>;

fn snapshot_config(
    timeout: Duration,
    proxy: Option<ureq::Proxy>,
    roots: ureq::tls::RootCerts,
) -> ureq::config::Config {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .proxy(proxy)
        .http_status_as_error(false)
        .max_redirects(0)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(roots)
                .build(),
        )
        .build()
}

fn request_snapshot(
    agent: &ureq::Agent,
    url: &str,
    tag: Option<&str>,
) -> Result<Option<SnapshotResponse>, (i64, String)> {
    let client = concat!("WFHelper-Rust/", env!("CARGO_PKG_VERSION"));
    let mut request = agent
        .get(url)
        .header("Accept", "application/json")
        .header("User-Agent", client)
        .header("x-wfhelper-client", client);
    if let Some(tag) = tag {
        request = request.header("If-None-Match", tag);
    }
    let response = request
        .call()
        .map_err(|_| (MIN_RETRY_MS, "Snapshot de prix indisponible.".into()))?;
    match response.status().as_u16() {
        304 if tag.is_some() => return Ok(None),
        429 => {
            let retry = response
                .headers()
                .get("Retry-After")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<i64>().ok())
                .unwrap_or(60);
            return Err((retry.saturating_mul(1000), "Le serveur de prix limite les requêtes. Les cotations conservées restent disponibles.".into()));
        }
        200 => {}
        _ => return Err((MIN_RETRY_MS, "Snapshot de prix indisponible.".into())),
    }
    Ok(Some(response))
}

fn request(app: &tauri::AppHandle, tag: Option<&str>, now: i64) -> Result<Refresh, (i64, String)> {
    let pilot = configured_pilot_url();
    let roots = match (pilot.as_deref(), std::env::var_os("WFHELPER_PRICE_PILOT_CA_PEM")) {
        (Some(url), Some(path)) if url.starts_with("https://127.0.0.1:") => {
            let cert = fs::read(path)
                .ok()
                .and_then(|bytes| ureq::tls::Certificate::from_pem(&bytes).ok())
                .ok_or((MIN_RETRY_MS, "Certificat local du pilote de prix illisible.".into()))?;
            ureq::tls::RootCerts::new_with_certs(&[cert])
        }
        _ => ureq::tls::RootCerts::PlatformVerifier,
    };
    let agent = ureq::Agent::new_with_config(snapshot_config(
        Duration::from_secs(8),
        ureq::Proxy::try_from_env(),
        roots,
    ));
    let Some(mut response) = request_snapshot(&agent, pilot.as_deref().unwrap_or(URL), tag)? else {
        return Ok(Refresh::Unchanged);
    };
    let etag = response
        .headers()
        .get("ETag")
        .and_then(|tag| tag.to_str().ok())
        .filter(|tag| usable_etag(tag))
        .map(str::to_owned);
    let bytes = response
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_vec()
        .map_err(|_| (MIN_RETRY_MS, "Snapshot de prix illisible.".into()))?;
    let snapshot = parse_snapshot(&bytes, now).map_err(|error| (MIN_RETRY_MS, error))?;
    let catalog = catalog(app).map_err(|_| {
        (
            MIN_RETRY_MS,
            "Catalogue de correspondances du Marché indisponible.".into(),
        )
    })?;
    let prices = project_quotes(&snapshot, &catalog, unix_now_ms().unwrap_or(now));
    if prices.is_empty() {
        return Err((
            MIN_RETRY_MS,
            "Snapshot sans cotation récente compatible.".into(),
        ));
    }
    Ok(Refresh::Updated(StoredSnapshot {
        version: 3,
        generated_at: snapshot.generated_at,
        checked_at: now,
        etag,
        prices,
    }))
}

static LOAD: Mutex<()> = Mutex::new(());

pub(in crate::market_view) fn refresh(app: &tauri::AppHandle, wait_for_pending: bool) {
    let _loading = if wait_for_pending {
        let Ok(guard) = LOAD.lock() else { return };
        guard
    } else {
        let Ok(guard) = LOAD.try_lock() else { return };
        guard
    };
    let Ok(now) = unix_now_ms() else { return };
    let path = cache_path(app);
    let tag = {
        let Ok(mut state) = CACHE.lock() else { return };
        initialize(&mut state, path.as_deref(), now);
        if !state.can_refresh(now) {
            return;
        }
        state
            .data
            .as_ref()
            .filter(|data| {
                data.prices
                    .values()
                    .any(|entry| entry.expires_at(now).is_some())
            })
            .and_then(|data| data.etag.clone())
    };

    let result = request(app, tag.as_deref(), now);
    let Ok(mut state) = CACHE.lock() else { return };
    let finished = unix_now_ms().unwrap_or(now);
    let changed = match result {
        Ok(Refresh::Updated(data))
            if state
                .data
                .as_ref()
                .is_none_or(|prior| data.generated_at >= prior.generated_at) =>
        {
            state.data = Some(data);
            true
        }
        Ok(Refresh::Unchanged) => {
            if let Some(data) = &mut state.data {
                data.checked_at = finished;
                // The next refresh omits the ETag if all records expired during the request.
                data.prices
                    .retain(|_, entry| entry.expires_at(finished).is_some());
            }
            true
        }
        Ok(Refresh::Updated(_)) => {
            state.fail(
                finished,
                MIN_RETRY_MS,
                "Snapshot de prix antérieur à la copie conservée.".into(),
            );
            false
        }
        Err((wait, warning)) => {
            state.fail(finished, wait, warning);
            false
        }
    };
    if changed {
        state.warning = None;
        if let Some((path, data)) = path.as_deref().zip(state.data.as_ref()) {
            if save_cache(path, data).is_err() {
                state.warning = Some("Cotations disponibles pour cette session.".into());
            }
        }
    }
}

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod tests;
