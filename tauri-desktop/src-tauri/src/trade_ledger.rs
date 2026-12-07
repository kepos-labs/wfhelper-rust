use crate::history_view::inventory::write_json_atomically;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, Read},
    path::Path,
    sync::Mutex,
};
use wfhelper_rust::trade_history::{self, LedgerIdentity, Trade, TradeDirection, TradeKind};

#[path = "trade_gdpr.rs"]
mod gdpr;

const VERSION: u32 = 1;
const LIMIT: u64 = 32 * 1024 * 1024;
const MAX_ROWS: usize = 200_000;
static REVISION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(super) fn revision() -> usize {
    REVISION.load(std::sync::atomic::Ordering::Acquire)
}

static WRITE: Mutex<()> = Mutex::new(());

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ledger {
    version: u32,
    pub(crate) rows: Vec<Value>,
    #[serde(skip)]
    pub(crate) trades: Vec<Trade>,
}

#[derive(Default, Serialize)]
pub(crate) struct ImportReport {
    pub(crate) added: usize,
    pub(crate) duplicates: usize,
    pub(crate) conflicts: usize,
    pub(crate) rejected: usize,
    pub(crate) rejected_items: usize,
}

fn normalized(trade: &Trade, identity: LedgerIdentity) -> Value {
    let items = trade
        .items
        .iter()
        .map(|item| {
            json!({
                "displayName": item.display_name, "internalName": item.internal_name,
                "wfmSlug": item.market_slug, "count": item.quantity,
                "direction": match item.direction {
                    TradeDirection::Given => "given",
                    TradeDirection::Received => "received",
                    TradeDirection::Unknown => "unknown",
                },
            })
        })
        .collect::<Vec<_>>();
    let mut row = json!({
        "id": identity.id, "date": trade.date, "platChange": trade.platinum,
        "type": match trade.kind {
            TradeKind::Sale => "sale",
            TradeKind::Purchase => "purchase",
            TradeKind::Trade => "trade",
        },
        "items": items, "itemsIncomplete": trade.items_incomplete,
    });
    for (field, value) in [
        (
            "sourceRecordId",
            identity.source_record_id.map(Value::String),
        ),
        ("partner", identity.partner.map(Value::String)),
        ("source", identity.source.map(Value::String)),
        ("editedAt", identity.edited_at.map(Value::String)),
        ("credits", trade.credits.map(Value::from)),
        ("tradeTax", trade.tax.map(Value::from)),
    ] {
        if let Some(value) = value {
            row[field] = value;
        }
    }
    row
}

fn rows(bytes: &[u8]) -> Result<(Vec<Value>, Vec<Trade>, ImportReport), String> {
    let (history, identities) =
        trade_history::parse_ledger_json(bytes).map_err(|error| error.to_string())?;
    let report = ImportReport {
        duplicates: history.duplicate_trades,
        rejected: history.rejected_trades,
        rejected_items: history.rejected_items,
        ..ImportReport::default()
    };
    Ok((
        history
            .trades
            .iter()
            .zip(identities)
            .map(|(trade, id)| normalized(trade, id))
            .collect(),
        history.trades,
        report,
    ))
}

pub(crate) fn read(path: &Path) -> Result<Ledger, String> {
    let mut input = match File::open(path) {
        Ok(file) => file.take(LIMIT + 1),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Ledger {
                version: VERSION,
                rows: Vec::new(),
                trades: Vec::new(),
            });
        }
        Err(_) => return Err("Lecture du registre impossible.".into()),
    };
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .map_err(|_| "Lecture du registre impossible.")?;
    if bytes.len() as u64 > LIMIT {
        return Err("Registre trop volumineux.".into());
    }
    let mut ledger: Ledger = serde_json::from_slice(&bytes).map_err(|_| "Registre illisible.")?;
    if ledger.version != VERSION {
        return Err("Version de registre non prise en charge.".into());
    }
    let row_bytes = serde_json::to_vec(&ledger.rows).map_err(|_| "Registre invalide.")?;
    let (validated, trades, _) = rows(&row_bytes)?;
    let mut ids = HashSet::new();
    let mut source_ids = HashSet::new();
    let unique = ledger.rows.iter().all(|row| {
        row["id"].as_str().is_some_and(|id| ids.insert(id))
            && row["sourceRecordId"]
                .as_str()
                .is_none_or(|id| source_ids.insert(id))
    });
    if validated != ledger.rows || !unique {
        return Err("Registre invalide.".into());
    }
    ledger.trades = trades;
    Ok(ledger)
}

fn write(path: &Path, ledger: &Ledger) -> Result<(), String> {
    if ledger.rows.len() > MAX_ROWS
        || serde_json::to_vec(ledger).map_or(true, |bytes| bytes.len() as u64 > LIMIT)
    {
        return Err("Registre trop volumineux.".into());
    }
    write_json_atomically(path, ledger).map_err(|_| "Enregistrement du registre impossible.")?;
    REVISION.fetch_add(1, std::sync::atomic::Ordering::Release);
    Ok(())
}

pub(crate) fn import(path: &Path, bytes: &[u8]) -> Result<ImportReport, String> {
    let _guard = WRITE
        .lock()
        .map_err(|_| "Registre temporairement indisponible.")?;
    let mut ledger = read(path)?;
    let report = merge(&mut ledger, bytes)?;
    if report.added > 0 {
        write(path, &ledger)?;
    }
    Ok(report)
}

pub(crate) fn preview(path: &Path, bytes: &[u8]) -> Result<ImportReport, String> {
    merge(&mut read(path)?, bytes)
}

#[derive(Eq, Hash, PartialEq)]
struct TradeMatchKey {
    kind: String,
    platinum: u64,
    items: Vec<(String, u64)>,
}

fn match_key(row: &Value) -> Option<TradeMatchKey> {
    let mut items = row["items"]
        .as_array()?
        .iter()
        .map(|item| {
            Some((
                normalized_match_text(item["displayName"].as_str()?),
                item["count"].as_u64()?,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    if items.is_empty() || row["itemsIncomplete"] == true {
        return None;
    }
    items.sort_unstable();
    Some(TradeMatchKey {
        kind: row["type"].as_str()?.to_owned(),
        platinum: row["platChange"].as_u64()?,
        items,
    })
}

fn normalized_match_text(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn match_date(row: &Value) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_rfc3339(row["date"].as_str()?).ok()
}

struct LiveTrade {
    date: chrono::DateTime<chrono::FixedOffset>,
    partner: String,
    available: bool,
}

fn match_live_trade(index: &mut HashMap<TradeMatchKey, Vec<LiveTrade>>, row: &Value) -> bool {
    let Some((key, date)) = match_key(row).zip(match_date(row)) else {
        return false;
    };
    let Some(candidates) = index.get_mut(&key) else {
        return false;
    };
    let partner = row["partner"]
        .as_str()
        .map(normalized_match_text)
        .unwrap_or_default();
    let candidate = candidates
        .iter_mut()
        .filter(|candidate| {
            candidate.available
                && (partner.is_empty()
                    || candidate.partner.is_empty()
                    || partner == candidate.partner)
        })
        .filter_map(|candidate| {
            let distance = (date - candidate.date).num_milliseconds().unsigned_abs();
            (distance <= 24 * 60 * 60 * 1000).then_some((distance, candidate))
        })
        .min_by_key(|(distance, _)| *distance);
    if let Some((_, candidate)) = candidate {
        candidate.available = false;
        return true;
    }
    false
}

fn merge(ledger: &mut Ledger, bytes: &[u8]) -> Result<ImportReport, String> {
    if bytes.len() as u64 > LIMIT {
        return Err("Export du registre trop volumineux.".into());
    }
    let content = std::str::from_utf8(bytes)
        .map_err(|_| "Ce fichier d’échanges doit être encodé en UTF-8.")?;
    let content = content.trim_start_matches('\u{feff}').trim_start();
    let normalized = if content.starts_with(['[', '{']) {
        serde_json::from_str::<Value>(content)
            .ok()
            .map(|value| gdpr::convert(&value))
            .transpose()?
            .flatten()
    } else {
        Some(gdpr::convert_csv(content.as_bytes())?)
    };
    let normalized = normalized
        .map(|rows| serde_json::to_vec(&rows))
        .transpose()
        .map_err(|error| error.to_string())?;
    let raw_import = normalized.is_some();
    let bytes = normalized.as_deref().unwrap_or(bytes);
    let (incoming, _, mut report) = rows(bytes)?;
    if incoming.is_empty() && report.rejected > 0 {
        return Err("Aucun échange valide dans cet export.".into());
    }
    let mut ids = HashMap::new();
    let mut source_ids = HashMap::new();
    for (pos, row) in ledger.rows.iter().enumerate() {
        ids.insert(row["id"].as_str().unwrap_or_default().to_owned(), pos);
        if let Some(id) = row["sourceRecordId"].as_str() {
            source_ids.insert(id.to_owned(), pos);
        }
    }
    let mut incoming_rows = Vec::new();
    let mut live_trades = HashMap::<_, Vec<_>>::new();
    if raw_import {
        for row in &ledger.rows {
            if row["source"]
                .as_str()
                .is_some_and(|source| source != "live")
            {
                continue;
            }
            if let Some((key, date)) = match_key(row).zip(match_date(row)) {
                live_trades.entry(key).or_default().push(LiveTrade {
                    date,
                    partner: row["partner"]
                        .as_str()
                        .map(normalized_match_text)
                        .unwrap_or_default(),
                    available: true,
                });
            }
        }
    }
    for row in incoming {
        let id = row["id"].as_str().unwrap_or_default();
        let source = row["sourceRecordId"].as_str();
        let by_id = ids.get(id).copied();
        let by_source = source.and_then(|id| source_ids.get(id)).copied();
        if let Some(pos) = by_id.or(by_source) {
            let previous = ledger
                .rows
                .get(pos)
                .unwrap_or_else(|| &incoming_rows[pos - ledger.rows.len()]);
            let conflicting_identity = by_id.zip(by_source).is_some_and(|(a, b)| a != b)
                || by_id.is_some()
                    && source.is_some()
                    && previous["sourceRecordId"].as_str().is_some()
                    && source != previous["sourceRecordId"].as_str();
            if conflicting_identity
                || previous["date"] != row["date"]
                || previous["items"] != row["items"]
            {
                report.conflicts += 1;
            } else {
                report.duplicates += 1;
            }
            continue;
        }
        if raw_import && match_live_trade(&mut live_trades, &row) {
            report.duplicates += 1;
            continue;
        }
        let pos = ledger.rows.len() + incoming_rows.len();
        ids.insert(id.into(), pos);
        if let Some(source) = source {
            source_ids.insert(source.into(), pos);
        }
        incoming_rows.push(row);
        report.added += 1;
    }
    ledger.rows.extend(incoming_rows);
    Ok(report)
}

pub(crate) fn export(path: &Path, ids: Vec<String>) -> Result<Vec<u8>, String> {
    let count = ids.len();
    let mut selected: HashSet<_> = ids.iter().map(String::as_str).collect();
    if count == 0 || count > MAX_ROWS || selected.len() != count {
        return Err("Sélection d’échanges invalide.".into());
    }
    let mut rows = Vec::with_capacity(count);
    for mut row in read(path)?.rows {
        if row["id"].as_str().is_some_and(|id| selected.remove(id)) {
            if let Some(record) = row.as_object_mut() {
                record.remove("partner");
            }
            rows.push(row);
        }
    }
    if !selected.is_empty() {
        return Err("Certains échanges sélectionnés sont introuvables.".into());
    }
    serde_json::to_vec(&rows).map_err(|_| "Export du registre impossible.".into())
}

pub(crate) fn edit(path: &Path, id: &str, patch: &Value) -> Result<Value, String> {
    let patch = patch
        .as_object()
        .filter(|patch| !patch.is_empty())
        .ok_or("Correction invalide.")?;
    for (key, value) in patch {
        let valid = match key.as_str() {
            "type" => matches!(value.as_str(), Some("sale" | "purchase" | "trade")),
            "platChange" => value.as_u64().is_some_and(|amount| amount <= 10_000_000),
            "partner" => {
                value.is_null()
                    || value.as_str().is_some_and(|text| {
                        text.chars().count() <= 120 && !text.chars().any(char::is_control)
                    })
            }
            "credits" | "tradeTax" => {
                value.is_null()
                    || value
                        .as_u64()
                        .is_some_and(|amount| amount <= 10_000_000_000)
            }
            _ => false,
        };
        if !valid {
            return Err("Correction invalide.".into());
        }
    }
    let _guard = WRITE
        .lock()
        .map_err(|_| "Registre temporairement indisponible.")?;
    let mut ledger = read(path)?;
    let row = ledger
        .rows
        .iter_mut()
        .find(|row| row["id"].as_str() == Some(id))
        .and_then(Value::as_object_mut)
        .ok_or("Échange introuvable.")?;
    for (key, value) in patch {
        let edited = if key == "partner" {
            value
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(Value::from)
        } else {
            (!value.is_null()).then(|| value.clone())
        };
        if let Some(edited) = edited {
            row.insert(key.clone(), edited);
        } else {
            row.remove(key);
        }
    }
    row.insert(
        "editedAt".into(),
        Utc::now()
            .to_rfc3339_opts(SecondsFormat::Millis, true)
            .into(),
    );
    let changed = Value::Object(row.clone());
    write(path, &ledger)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn event(id: &str, record: &str) -> Value {
        json!({
            "id":id, "sourceRecordId":record, "source":"gdpr", "partner":"Local test player",
            "date":"2026-01-02T03:04:05Z", "type":"sale", "platChange":25,
            "credits":0, "tradeTax":150, "items":[]
        })
    }

    #[test]
    fn one_live_exchange_matches_only_one_identical_raw_row_and_preserves_edits() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ledger.json");
        let live = json!([{
            "id":"live-1", "source":"live", "date":"2025-03-04T18:31:00Z",
            "type":"sale", "platChange":45, "partner":"Tenno Test",
            "items":[{"displayName":"Ash Prime Chassis","count":1,"direction":"given"}]
        }])
        .to_string();
        import(&path, live.as_bytes()).unwrap();
        edit(&path, "live-1", &json!({"partner":"Tenno Test"})).unwrap();
        let before = fs::read(&path).unwrap();
        let csv = b"Date,Type,Item,Platinum,Partner\n2025-03-04T18:30:00Z,Sale,Ash Prime Chassis,45,tenno test\n2025-03-04T18:30:00Z,Sale,Ash Prime Chassis,45,tenno test\n";
        let review = preview(&path, csv).unwrap();
        assert_eq!((review.added, review.duplicates), (1, 1));
        assert_eq!(fs::read(&path).unwrap(), before);
        let report = import(&path, csv).unwrap();
        assert_eq!((report.added, report.duplicates), (1, 1));
        let ledger = read(&path).unwrap();
        assert_eq!(ledger.rows.len(), 2);
        assert_eq!(ledger.rows[0]["id"], "live-1");
        assert!(ledger.rows[0]["editedAt"].is_string());
        let after = fs::read(&path).unwrap();
        let replay = import(&path, csv).unwrap();
        assert_eq!((replay.added, replay.duplicates), (0, 2));
        assert_eq!(fs::read(&path).unwrap(), after);
        let other_partner = b"Date,Type,Item,Platinum,Partner\n2025-03-04T18:30:00Z,Sale,Ash Prime Chassis,45,Another player\n";
        assert_eq!(preview(&path, other_partner).unwrap().added, 1);
    }

    #[test]
    fn csv_review_preserves_quoted_items_and_rejects_bad_rows() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ledger.json");
        let csv = b"Date;Type;Item;Platinum\r\n2025-03-04T18:30:00Z;Sale;\"Ash Prime, Chassis\";45\r\nbad;Sale;Forma;5\r\n";
        let checked = preview(&path, csv).unwrap();
        assert_eq!((checked.added, checked.rejected), (1, 1));
        assert!(!path.exists());
        assert_eq!(import(&path, csv).unwrap().added, 1);
        assert_eq!(
            read(&path).unwrap().rows[0]["items"][0]["displayName"],
            "Ash Prime, Chassis"
        );
        assert_eq!(import(&path, csv).unwrap().duplicates, 1);
    }

    #[test]
    fn raw_exchange_import_keeps_distinct_identical_rows_and_is_safe_to_replay() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ledger.json");
        let raw = br#"{"tradeHistory":[
            {"Date":"2025-03-04T18:30:00Z","Type":"Sale","Item":"Ash Prime Chassis","Platinum":45},
            {"Date":"2025-03-04T18:30:00Z","Type":"Sale","Item":"Ash Prime Chassis","Platinum":45},
            {"Date":"invalide","Type":"Purchase","Item":"Nikana Prime Blade","Platinum":30}
        ]}"#;
        let checked = preview(&path, raw).unwrap();
        assert_eq!(
            (checked.added, checked.duplicates, checked.rejected),
            (2, 0, 1)
        );
        assert!(!path.exists());
        assert_eq!(import(&path, raw).unwrap().added, 2);
        let ledger = read(&path).unwrap();
        assert_ne!(
            ledger.rows[0]["sourceRecordId"],
            ledger.rows[1]["sourceRecordId"]
        );
        assert_eq!(ledger.rows[0]["source"], "gdpr");
        assert_eq!(
            ledger.rows[0]["items"][0]["displayName"],
            "Ash Prime Chassis"
        );
        let previous = fs::read(&path).unwrap();
        let replay = import(&path, raw).unwrap();
        assert_eq!(
            (replay.added, replay.duplicates, replay.rejected),
            (0, 2, 1)
        );
        assert_eq!(fs::read(&path).unwrap(), previous);
    }

    #[test]
    fn partner_correction_survives_reopen_and_reimport_but_stays_out_of_export() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ledger.json");
        let archive = json!([event("original", "row-1")]).to_string();
        import(&path, archive.as_bytes()).unwrap();
        edit(&path, "original", &json!({"partner":"  Joueur fictif É  "})).unwrap();
        assert_eq!(read(&path).unwrap().rows[0]["partner"], "Joueur fictif É");
        let prior = fs::read(&path).unwrap();
        assert!(edit(
            &path,
            "original",
            &json!({"partner":"name\ninfo","platChange":0})
        )
        .is_err());
        assert_eq!(fs::read(&path).unwrap(), prior);
        assert_eq!(import(&path, archive.as_bytes()).unwrap().duplicates, 1);
        assert_eq!(read(&path).unwrap().rows[0]["partner"], "Joueur fictif É");
        let exported = export(&path, vec!["original".into()]).unwrap();
        let rows: Vec<Value> = serde_json::from_slice(&exported).unwrap();
        assert!(rows[0].get("partner").is_none());
        let cleared = edit(&path, "original", &json!({"partner":" "})).unwrap();
        assert!(cleared.get("partner").is_none());
        import(&path, archive.as_bytes()).unwrap();
        assert!(read(&path).unwrap().rows[0].get("partner").is_none());
    }

    #[test]
    fn preview_writes_nothing_and_confirmation_recounts_against_current_ledger() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ledger.json");
        let mut bad = event("bad", "bad-record");
        bad["date"] = json!("invalid");
        let preview_file =
            json!([event("original", "row-1"), event("second", "row-2"), bad]).to_string();
        let candidate = preview_file.as_bytes();
        let reviewed = preview(&path, candidate).unwrap();
        assert_eq!(
            (reviewed.added, reviewed.duplicates, reviewed.rejected),
            (2, 0, 1)
        );
        assert!(!path.exists());
        let other = json!([event("other", "row-1")]).to_string();
        import(&path, other.as_bytes()).unwrap();
        let prior = fs::read(&path).unwrap();
        assert_eq!(preview(&path, candidate).unwrap().duplicates, 1);
        assert!(preview(&path, br#"{"tradeHistory":[{"price":10}]}"#).is_err());
        assert_eq!(fs::read(&path).unwrap(), prior);
        let committed = import(&path, candidate).unwrap();
        assert_eq!(
            (committed.added, committed.duplicates, committed.rejected),
            (1, 1, 1)
        );
        let replay = import(&path, candidate).unwrap();
        assert_eq!((replay.added, replay.duplicates), (0, 2));
        let ledger = read(&path).unwrap();
        assert_eq!(ledger.rows[1]["source"], "gdpr");
        assert_eq!(ledger.rows[1]["sourceRecordId"], "row-2");
    }

    #[test]
    fn edit_survives_reopen_duplicate_source_id_and_conflicting_reimport() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ledger.json");
        let first = json!([event("original", "row-1")]).to_string();
        let original = import(&path, first.as_bytes()).unwrap();
        assert_eq!(original.added, 1);
        assert_eq!(read(&path).unwrap().rows[0]["partner"], "Local test player");
        let changed = edit(&path, "original", &json!({"platChange":0,"credits":null})).unwrap();
        assert_eq!(changed["platChange"], 0);
        assert!(changed.get("credits").is_none());
        assert_eq!(changed["tradeTax"], 150);
        let duplicate = json!([
            event("original", "row-1"),
            event("renamed", "row-1"),
            event("original", "row-2")
        ])
        .to_string();
        let result = import(&path, duplicate.as_bytes()).unwrap();
        assert_eq!(
            (result.added, result.duplicates, result.conflicts),
            (0, 2, 1)
        );
        assert_eq!(read(&path).unwrap().rows, vec![changed]);
    }

    #[test]
    fn invalid_patches_and_corrupt_file_leave_original_bytes_untouched() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ledger.json");
        let payload = json!([event("original", "row-1")]).to_string();
        import(&path, payload.as_bytes()).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(edit(&path, "missing", &json!({"platChange":0})).is_err());
        assert!(edit(&path, "original", &json!({"platChange":-1,"tradeTax":0})).is_err());
        assert!(edit(&path, "original", &json!({"id":"other"})).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::write(&path, br#"{"version":1,"rows":[{}]}"#).unwrap();
        let corrupt = fs::read(&path).unwrap();
        assert!(import(&path, payload.as_bytes()).is_err());
        assert!(edit(&path, "original", &json!({"credits":0})).is_err());
        assert_eq!(fs::read(&path).unwrap(), corrupt);
    }
}
