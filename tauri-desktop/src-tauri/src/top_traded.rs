//! Public seven-day ranking. Independent of the VPS 48-hour price averages.
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    sync::Mutex,
    time::{Duration, UNIX_EPOCH},
};
use tauri::Manager;

const ENDPOINT: &str = "https://api.wfhelper.com/v1/top-traded";
const LIMIT: u64 = 512 * 1024;
const HOUR: u64 = 3_600_000;
const MAX_ROWS: usize = 100;
const MAX_SAFE: u64 = (1 << 53) - 1;

#[derive(Clone, Serialize)]
struct Item {
    slug: String,
    name: String,
    volume: u64,
    median: u64,
    value: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    thumb: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TopTradedDoc {
    generated_at: u64,
    window_days: u64,
    items: Vec<Item>,
    by_value: Vec<String>,
    stale: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    saved_at: u64,
    etag: Option<String>,
    doc: TopTradedDoc,
}

fn positive(v: &Value) -> Option<u64> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())?.round();
    (1.0..=MAX_SAFE as f64).contains(&n).then_some(n as u64)
}

fn slug(raw: &str) -> Option<String> {
    let s = raw.trim().to_lowercase();
    let boundary = |c: char| c.is_lowercase() || c.is_numeric();
    (s.chars().count() <= 120
        && boundary(s.chars().next()?)
        && s.chars().last().is_some_and(|c| boundary(c) || c == ')')
        && s.chars().all(|c| boundary(c) || "_()'’-".contains(c)))
    .then_some(s)
}

fn thumbnail(raw: &str) -> Option<String> {
    let path = raw
        .trim()
        .strip_prefix("https://warframe.market/static/assets/")
        .unwrap_or(raw.trim());
    (path.len() <= 300
        && path.split('/').all(|segment| {
            !matches!(segment, "" | "." | "..")
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        }))
    .then(|| path.to_owned())
}

// Apply the same checks to the file and to the public JSON response.
fn parse(raw: &Value, now: u64) -> Option<TopTradedDoc> {
    let generated_at = positive(&raw["generatedAt"])?;
    let window_days = positive(&raw["windowDays"])?;
    let rows = raw["items"].as_array()?;
    if raw["ok"] == false
        || generated_at > now.saturating_add(300_000)
        || window_days > 365
        || rows.len() > MAX_ROWS
    {
        return None;
    }
    let mut known = HashSet::new();
    let items: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            let slug = slug(row["slug"].as_str()?)?;
            let volume = positive(&row["volume"])?;
            let median = positive(&row["median"])?;
            let value = positive(&row["value"])
                .or_else(|| volume.checked_mul(median).filter(|n| *n <= MAX_SAFE))?;
            if !known.insert(slug.clone()) {
                return None;
            }
            Some(Item {
                slug,
                volume,
                median,
                value,
                name: row["name"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(120)
                    .collect(),
                thumb: row["thumb"].as_str().and_then(thumbnail),
            })
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    let by_value = raw["byValue"]
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_ROWS)
        .filter_map(Value::as_str)
        .filter(|s| known.remove(*s))
        .map(str::to_owned)
        .collect();
    Some(TopTradedDoc {
        generated_at,
        window_days,
        items,
        by_value,
        stale: false,
    })
}

fn etag(value: &str) -> Option<String> {
    let tag = value.strip_prefix("W/").unwrap_or(value);
    (value.len() <= 256
        && tag.len() >= 2
        && tag.starts_with('"')
        && tag.ends_with('"')
        && tag[1..tag.len() - 1]
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'"'))
    .then(|| value.to_owned())
}

fn read_cache(path: &Path, now: u64) -> Option<Stored> {
    let mut bytes = vec![];
    File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let raw: Value = serde_json::from_slice(&bytes).ok()?;
    let saved_at = positive(&raw["savedAt"])?;
    if now.checked_sub(saved_at)? > 24 * HOUR {
        return None;
    }
    Some(Stored {
        saved_at,
        doc: parse(&raw["doc"], now)?,
        etag: raw["etag"].as_str().and_then(etag),
    })
}

fn save_cache(path: &Path, stored: &Stored) -> std::io::Result<()> {
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut temp, stored)?;
    temp.flush()?;
    temp.persist(path)?;
    Ok(())
}

enum Reply {
    Unchanged,
    Updated(TopTradedDoc, Option<String>),
}

fn request(tag: Option<&str>, now: u64) -> Option<Reply> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .max_redirects(0)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    let client = concat!("WFHelper-Rust/", env!("CARGO_PKG_VERSION"));
    let mut req = ureq::Agent::new_with_config(config)
        .get(ENDPOINT)
        .header("Accept", "application/json")
        .header("User-Agent", client)
        .header("x-wfhelper-client", client);
    if let Some(tag) = tag {
        req = req.header("If-None-Match", tag);
    }
    let mut response = req.call().ok()?;
    match response.status().as_u16() {
        304 if tag.is_some() => return Some(Reply::Unchanged),
        200 => {}
        _ => return None,
    }
    let tag = response
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .and_then(etag);
    let bytes = response
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_vec()
        .ok()?;
    Some(Reply::Updated(
        parse(&serde_json::from_slice(&bytes).ok()?, now)?,
        tag,
    ))
}

fn load(
    path: Option<&Path>,
    now: u64,
    fetch: impl FnOnce(Option<&str>, u64) -> Option<Reply>,
) -> Option<TopTradedDoc> {
    let cache = path.and_then(|path| read_cache(path, now));
    if cache.as_ref().is_some_and(|c| now - c.saved_at < HOUR) {
        return cache.map(|c| c.doc);
    }
    let response = fetch(cache.as_ref().and_then(|c| c.etag.as_deref()), now);
    let next = match response {
        Some(Reply::Updated(doc, etag))
            if cache
                .as_ref()
                .is_none_or(|c| c.doc.generated_at <= doc.generated_at) =>
        {
            Stored {
                saved_at: now,
                etag,
                doc,
            }
        }
        Some(Reply::Unchanged) => Stored {
            saved_at: now,
            ..cache?
        },
        _ => {
            let mut doc = cache?.doc;
            doc.stale = true;
            return Some(doc);
        }
    };
    if let Some(path) = path {
        let _ = save_cache(path, &next);
    }
    Some(next.doc)
}

#[tauri::command]
pub(crate) async fn top_traded(app: tauri::AppHandle) -> Result<TopTradedDoc, String> {
    static FETCH: Mutex<()> = Mutex::new(());
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = FETCH.lock().map_err(|e| e.to_string())?;
        let now = UNIX_EPOCH.elapsed().map_err(|e| e.to_string())?.as_millis() as u64;
        let path = app
            .path()
            .app_cache_dir()
            .ok()
            .map(|dir| dir.join("top-traded-v1.json"));
        load(path.as_deref(), now, request).ok_or_else(|| "Classement public indisponible.".to_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: u64 = 1_798_000_000_000;

    #[test]
    #[ignore = "requires the public WFHelper ranking service"]
    fn public_ranking_contract() {
        let now = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        let Some(Reply::Updated(doc, tag)) = request(None, now) else {
            panic!("No valid public ranking");
        };
        assert_eq!(doc.window_days, 7);
        assert!(!doc.items.is_empty() && doc.items.len() <= MAX_ROWS);
        assert!(doc.items.windows(2).all(|pair| pair[0].volume >= pair[1].volume));
        if let Some(tag) = tag {
            assert!(matches!(request(Some(&tag), now), Some(Reply::Unchanged) | Some(Reply::Updated(..))));
        }
    }

    fn fixture() -> Value {
        json!({
            "generatedAt": NOW, "windowDays":7, "ok":true,
            "items":[
                {"slug":"ALPHA","name":"Alpha","median":5,"volume":14,"thumb":"items/thumbs/alpha.png"},
                {"slug":"alpha","volume":500,"median":55},
                {"slug":"../bad","median":3,"volume":4},
                {"slug":"beta","median":100,"volume":2,"thumb":"https://example.invalid/x.png"},
                {"slug":"gamma","median":0,"volume":20}
            ],
            "byValue":["beta","unknown","alpha","beta"]
        })
    }

    #[test]
    fn ranking_rejects_bad_boundaries_and_retains_unique_volume_and_value_orders() {
        let mut raw = fixture();
        let doc = parse(&raw, NOW).unwrap();
        assert_eq!(doc.items.len(), 2);
        assert_eq!(doc.items[0].slug, "alpha");
        assert_eq!(doc.items[0].value, 70);
        assert_eq!(doc.items[0].thumb.as_deref(), Some("items/thumbs/alpha.png"));
        assert!(doc.items[1].thumb.is_none());
        assert_eq!(doc.by_value, ["beta", "alpha"]);
        raw["windowDays"] = json!(366);
        assert!(parse(&raw, NOW).is_none());
        raw["windowDays"] = json!(7);
        raw["items"] = Value::Array(vec![raw["items"][0].clone(); 101]);
        assert!(parse(&raw, NOW).is_none());
    }

    #[test]
    fn ranking_etag_refresh_and_fallback_cannot_extend_a_failed_or_regressed_document() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ranking.json");
        let path = Some(file.as_path());
        let initial = load(path, NOW, |tag, now| {
            assert!(tag.is_none());
            Some(Reply::Updated(parse(&fixture(), now)?, Some("\"v1\"".into())))
        })
        .unwrap();
        assert!(!initial.stale);
        assert_eq!(
            load(path, NOW + HOUR - 1, |_, _| panic!("fresh cache"))
                .unwrap()
                .generated_at,
            NOW
        );
        let valid = load(path, NOW + HOUR, |tag, _| {
            assert_eq!(tag, Some("\"v1\""));
            Some(Reply::Unchanged)
        })
        .unwrap();
        assert!(!valid.stale);
        assert!(load(path, NOW + 2 * HOUR, |_, _| None).unwrap().stale);
        let older = load(path, NOW + 3 * HOUR, |_, _| {
            let mut doc = parse(&fixture(), NOW)?;
            doc.generated_at -= 1;
            Some(Reply::Updated(doc, None))
        })
        .unwrap();
        assert_eq!(older.generated_at, NOW);
        assert!(older.stale);
        assert!(load(path, NOW + 25 * HOUR + 1, |tag, _| {
            assert!(tag.is_none());
            None
        })
        .is_none());
        fs::write(&file, b"{").unwrap();
        assert!(load(path, NOW, |_, _| None).is_none());
    }
}
