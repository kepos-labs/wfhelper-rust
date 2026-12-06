use serde_json::Value;
use std::collections::BTreeMap;
#[cfg(windows)]
use std::{sync::Mutex, time::{Duration, Instant, UNIX_EPOCH}};
#[cfg(windows)]
use tauri::Manager;
#[cfg(windows)]
use wfhelper_rust::relics;
use wfhelper_rust::relics::Reward;

#[cfg(windows)]
const PRICE_URL: &str = "https://api.wfhelper.com/v1/snapshot?client=closed-average-v3";
const PRICE_MAX_AGE: u64 = 48 * 60 * 60 * 1000;
type Prices = BTreeMap<String, (u64, f64)>;
#[cfg(windows)]
static PRICES: Mutex<Prices> = Mutex::new(BTreeMap::new());
#[cfg(windows)]
static LAST_LOAD: Mutex<Option<Instant>> = Mutex::new(None);

#[cfg(windows)]
fn now_ms() -> u64 { UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as u64 }

fn prices(snapshot: &Value, now: u64) -> Option<Prices> {
    let rows = snapshot["prices"].as_object()?;
    Some(rows.iter().filter_map(|(slug, row)| {
        if row["status"] != "ok" || row["priceBasis"] != "closed-volume-average-48h-v1" { return None; }
        let timestamp = row["timestamp"].as_u64()?;
        let age = now.checked_sub(timestamp)?;
        let price = row["median"].as_f64().filter(|value| value.is_finite() && *value > 0.0)?;
        (age <= PRICE_MAX_AGE).then(|| (slug.clone(), (timestamp, price)))
    }).collect())
}

#[cfg(windows)]
pub(crate) fn prewarm(app: tauri::AppHandle) {
    let Ok(mut last) = LAST_LOAD.lock() else { return };
    if last.is_some_and(|time| time.elapsed() < Duration::from_secs(120)) { return; }
    *last = Some(Instant::now());
    tauri::async_runtime::spawn_blocking(move || {
        if crate::market_view::catalog(&app).is_err() { return; }
        let Ok(payload) = crate::fetch_json(PRICE_URL) else { return };
        if let (Some(fresh), Ok(mut cache)) = (prices(&payload, now_ms()), PRICES.lock()) {
            *cache = fresh;
        }
    });
}

fn expected(rewards: &[Reward], value: impl Fn(&Reward) -> Option<f64>) -> Option<f64> {
    let total: f64 = rewards.iter().map(|reward| reward.chance).sum();
    if !total.is_finite() || (total - 100.0).abs() > 0.1 {
        return None;
    }
    rewards.iter().try_fold(0.0, |sum, reward| {
        Some(sum + value(reward)? * reward.chance / total)
    })
}

#[cfg(windows)]
pub(crate) fn body(app: &tauri::AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<Mutex<crate::Library>>();
    let mut library = state.lock().map_err(|error| error.to_string())?;
    crate::refresh_inventory(&mut library)?;
    if library.inventory_disabled || library.inventory.modified().is_none() {
        return Err("Connecte un inventaire pour afficher tes reliques.".into());
    }
    let catalog = library.catalog.as_ref().ok_or("Catalogue de reliques indisponible.")?;
    let market = crate::market_view::cached_catalog(app);
    let bulk = PRICES.lock().map_err(|error| error.to_string())?;
    let now = now_ms();
    let mut rows: Vec<_> = relics::owned(&library.inventory.rows).into_iter().filter_map(|(id, count)| {
        let entry = catalog.get(id)?;
        let platinum = expected(&entry.rewards, |reward| {
            let id = reward.item_id.as_deref()?;
            if id == crate::FORMA_BLUEPRINT { return Some(0.0); }
            let slug = &market.as_ref()?.by_game_ref(id)?.slug;
            let (time, price) = bulk.get(slug)?;
            (now.saturating_sub(*time) <= PRICE_MAX_AGE).then_some(*price)
        });
        let ducats = expected(&entry.rewards, |reward| {
            let id = reward.item_id.as_deref();
            if id == Some(crate::FORMA_BLUEPRINT) { return Some(0.0); }
            reward.ducats.or_else(|| library.components.get(id?).and_then(|(_, value)| *value)).map(|value| value as f64)
        });
        Some((entry, relics::variant(id).1, count, platinum, ducats))
    }).collect();
    rows.sort_by(|a, b| {
        fn order(a: Option<f64>, b: Option<f64>) -> std::cmp::Ordering {
            b.unwrap_or(-1.0).total_cmp(&a.unwrap_or(-1.0))
        }
        order(a.3, b.3).then_with(|| order(a.4, b.4)).then_with(|| a.0.name.cmp(&b.0.name))
    });
    if rows.is_empty() { return Ok(None); }
    let mut lines: Vec<_> = rows.iter().take(6).map(|(entry, quality, count, platinum, ducats)| {
        let amount = |value: Option<f64>, unit| value.map_or_else(|| format!("— {unit}"), |value| format!("{value:.1} {unit}").replace('.', ","));
        let vault = if entry.vaulted == Some(true) { " · Voûte" } else { "" };
        let name: String = entry.name.chars().filter(|ch| !ch.is_control()).take(44).collect();
        format!("{count}× {name} {quality}{vault} · {} / {}", amount(*platinum, "p"), amount(*ducats, "d"))
    }).collect();
    if rows.len() > lines.len() { lines.push(format!("{} variantes en stock", rows.len())); }
    Ok(Some(lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_profit_keeps_missing_prices_distinct_from_zero() {
        let make = |name: &str, chance| Reward { name: name.into(), chance, item_id: None, rarity: None, image: None, ducats: None };
        let rewards = [make("Forma", 75.0), make("Pièce", 25.0)];
        assert_eq!(expected(&rewards, |row| Some(if row.name == "Forma" { 0.0 } else { 40.0 })), Some(10.0));
        assert_eq!(expected(&rewards, |row| (row.name == "Forma").then_some(0.0)), None);
        assert_eq!(expected(&rewards[1..], |_| Some(40.0)), None);
    }

    #[test]
    fn bulk_prices_reject_stale_future_and_other_statistics() {
        let now = PRICE_MAX_AGE + 10;
        let row = |time, basis| serde_json::json!({"status":"ok", "median":21.2, "timestamp":time, "priceBasis":basis});
        let good = "closed-volume-average-48h-v1";
        let data = serde_json::json!({"prices": {"fresh":row(10,good), "old":row(9,good), "future":row(now+1,good), "sell":row(now,"sell")}});
        assert_eq!(prices(&data, now).unwrap(), BTreeMap::from([("fresh".into(), (10, 21.2))]));
    }
}
