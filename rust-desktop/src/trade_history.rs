//! Read-only import of the upstream trade log and its JSON ledger export.
//! Keep the item and currency fields needed by the History view. Partner
//! names and upstream record IDs stay out of the public model and diagnostics.

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_wfhelper_rows_without_retaining_partner_or_record_ids() {
        let trade = json!({
            "id": "test-internal-record-id",
            "date": "2026-01-02T03:04:05.000Z",
            "type": "sale", "platChange": 8, "credits": 0, "tradeTax": 1000,
            "partner": "test-counterparty-name", "source": "live",
            "items": [
                {"displayName": "Lok Prime Barrel", "internalName": "/Lotus/Items/Test",
                 "count": 2, "direction": "given"},
                {"displayName": "Ducats", "count": 1}
            ]
        });
        let export = json!([trade.clone(), trade]);
        let history = parse_json(export.to_string().as_bytes()).unwrap();
        assert_eq!(history.trades.len(), 1);
        assert_eq!(history.duplicate_trades, 1);
        let trade = &history.trades[0];
        assert_eq!(trade.kind, TradeKind::Sale);
        assert_eq!(trade.platinum, 8);
        assert_eq!(trade.credits, Some(0));
        assert_eq!(trade.tax, Some(1000));
        assert_eq!(trade.items[0].direction, TradeDirection::Given);
        assert_eq!(trade.items[1].direction, TradeDirection::Unknown);
        assert!(!format!("{history:?}").contains("test-counterparty-name"));
        assert!(!format!("{history:?}").contains("test-internal-record-id"));
    }

    #[test]
    fn distinguishes_partial_bad_rows_from_unreadable_exports() {
        let export = json!([
            {"id": "1", "date": "2026-02-29T00:00:00Z", "type": "trade", "platChange": 0, "items": []},
            {"id": "2", "date": "2024-02-29T15:00:00+01:00", "type": "purchase", "platChange": 1.5, "items": []},
            {"id": "3", "date": "2024-02-29T15:00:00+01:00", "type": "purchase", "platChange": 7,
             "items": [{"displayName": "Test", "count": 3, "direction": "received"},
                       {"displayName": "Invalid count", "count": -1, "direction": "given"}]}
        ]);
        let history = parse_json(export.to_string().as_bytes()).unwrap();
        assert_eq!(history.rejected_trades, 2);
        assert_eq!(history.rejected_items, 1);
        assert_eq!(history.trades[0].items.len(), 1);
        assert!(history.trades[0].items_incomplete);
        assert_eq!(
            parse_json(br#"{"trades":[]}"#),
            Err(TradeImportError::WrongShape)
        );
        assert_eq!(parse_json(b"[{"), Err(TradeImportError::MalformedJson));
    }
}
use serde_json::Value;
use std::{collections::HashSet, fmt, fs::File, io::Read, path::Path};

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_ROWS: usize = 200_000;
const MAX_ITEMS: usize = 12;

#[derive(Debug, PartialEq, Eq)]
pub struct TradeHistory {
    pub trades: Vec<Trade>,
    pub duplicate_trades: usize,
    pub rejected_trades: usize,
    pub rejected_items: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Trade {
    pub date: String,
    pub kind: TradeKind,
    pub platinum: u64,
    pub credits: Option<u64>,
    pub tax: Option<u64>,
    pub items: Vec<TradeItem>,
    pub items_incomplete: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TradeItem {
    pub display_name: String,
    pub internal_name: Option<String>,
    pub market_slug: Option<String>,
    pub quantity: u64,
    pub direction: TradeDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeKind {
    Sale,
    Purchase,
    Trade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeDirection {
    Given,
    Received,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeImportError {
    Read,
    TooLarge,
    MalformedJson,
    WrongShape,
    TooManyRows,
}

impl fmt::Display for TradeImportError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Read => "Impossible de lire le fichier des échanges",
            Self::TooLarge => "Le fichier des échanges dépasse 32 Mio",
            Self::MalformedJson => "Le JSON des échanges est illisible",
            Self::WrongShape => "Le JSON doit contenir une liste d’échanges WFHelper",
            Self::TooManyRows => "Le fichier des échanges dépasse 200 000 lignes",
        })
    }
}

impl std::error::Error for TradeImportError {}

pub fn load_json(path: &Path) -> Result<TradeHistory, TradeImportError> {
    let file = File::open(path).map_err(|_| TradeImportError::Read)?;
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| TradeImportError::Read)?;
    parse_json(&bytes)
}

/// Accept the array written by tradeTracker or exported by tradeLedgerIpc.
/// The first valid occurrence of a repeated record ID wins.
pub fn parse_json(bytes: &[u8]) -> Result<TradeHistory, TradeImportError> {
    parse_rows(bytes, true, |_, _| {})
}

/// Read the same validated rows with controlled identity metadata for explicit
/// ledger imports. Anonymous history readers continue to omit those fields.
pub fn parse_ledger_json(
    bytes: &[u8],
) -> Result<(TradeHistory, Vec<LedgerIdentity>), TradeImportError> {
    let mut identities = Vec::new();
    let history = parse_rows(bytes, false, |id, row| {
        let text = |key| bounded_text(&row[key], 180).map(str::to_owned);
        identities.push(LedgerIdentity {
            id: id.into(),
            source_record_id: text("sourceRecordId"),
            partner: bounded_text(&row["partner"], 120).map(str::to_owned),
            source: row["source"]
                .as_str()
                .filter(|source| matches!(*source, "live" | "gdpr"))
                .map(str::to_owned),
            edited_at: bounded_text(&row["editedAt"], 64)
                .filter(|date| valid_date(date))
                .map(str::to_owned),
        });
    })?;
    Ok((history, identities))
}

pub struct LedgerIdentity {
    pub id: String,
    pub source_record_id: Option<String>,
    pub partner: Option<String>,
    pub source: Option<String>,
    pub edited_at: Option<String>,
}

fn parse_rows(
    bytes: &[u8],
    deduplicate: bool,
    mut accepted: impl FnMut(&str, &Value),
) -> Result<TradeHistory, TradeImportError> {
    if bytes.len() > MAX_BYTES {
        return Err(TradeImportError::TooLarge);
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let value: Value =
        serde_json::from_slice(bytes).map_err(|_| TradeImportError::MalformedJson)?;
    let rows = value.as_array().ok_or(TradeImportError::WrongShape)?;
    if rows.len() > MAX_ROWS {
        return Err(TradeImportError::TooManyRows);
    }
    let mut seen = HashSet::new();
    let mut history = TradeHistory {
        trades: Vec::new(),
        duplicate_trades: 0,
        rejected_trades: 0,
        rejected_items: 0,
    };
    for row in rows {
        let Some((id, trade, rejected_items)) = parse_trade(row) else {
            history.rejected_trades += 1;
            continue;
        };
        if !deduplicate || seen.insert(id) {
            accepted(id, row);
            history.trades.push(trade);
            history.rejected_items += rejected_items;
        } else {
            history.duplicate_trades += 1;
        }
    }
    Ok(history)
}

fn parse_trade(row: &Value) -> Option<(&str, Trade, usize)> {
    let id = bounded_text(&row["id"], 180)?;
    let date = bounded_text(&row["date"], 64).filter(|date| valid_date(date))?;
    let kind = match row["type"].as_str()? {
        "sale" => TradeKind::Sale,
        "purchase" => TradeKind::Purchase,
        "trade" => TradeKind::Trade,
        _ => return None,
    };
    let platinum = row["platChange"]
        .as_u64()
        .filter(|&value| value <= 10_000_000)?;
    let raw_items = row["items"]
        .as_array()
        .filter(|items| items.len() <= MAX_ITEMS)?;
    let items = raw_items.iter().filter_map(parse_item).collect::<Vec<_>>();
    if !raw_items.is_empty() && items.is_empty() {
        return None;
    }
    let rejected_items = raw_items.len() - items.len();
    let optional_amount = |key| row[key].as_u64().filter(|&value| value <= 10_000_000_000);
    Some((
        id,
        Trade {
            date: date.to_owned(),
            kind,
            platinum,
            credits: optional_amount("credits"),
            tax: optional_amount("tradeTax"),
            items,
            items_incomplete: rejected_items > 0 || row["itemsIncomplete"] == true,
        },
        rejected_items,
    ))
}

fn parse_item(item: &Value) -> Option<TradeItem> {
    let direction = match item["direction"].as_str() {
        Some("given") => TradeDirection::Given,
        Some("received") => TradeDirection::Received,
        _ => TradeDirection::Unknown,
    };
    Some(TradeItem {
        display_name: bounded_text(&item["displayName"], 160)?.to_owned(),
        internal_name: bounded_text(&item["internalName"], 240).map(str::to_owned),
        market_slug: bounded_text(&item["wfmSlug"], 160).map(str::to_owned),
        quantity: item["count"]
            .as_u64()
            .filter(|value| (1..=9999).contains(value))?,
        direction,
    })
}

fn bounded_text(value: &Value, limit: usize) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| {
        !text.is_empty() && text.chars().count() <= limit && !text.chars().any(char::is_control)
    })
}

// WFHelper writes ISO datetimes. Validate actual dates rather than trusting a
// date-shaped prefix that could place an invalid row into the wrong day.
fn valid_date(date: &str) -> bool {
    let Some((day, time)) = date.split_once('T') else {
        return false;
    };
    let Some(year) = number(day.get(..4), 4, 9999).filter(|&year| year != 0) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        0,
        31,
        28 + u32::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let Some(month) = number(day.get(5..7), 2, 12) else {
        return false;
    };
    if day.len() != 10
        || day.get(4..5) != Some("-")
        || day.get(7..8) != Some("-")
        || !number(day.get(8..), 2, days[month as usize]).is_some_and(|day| day != 0)
    {
        return false;
    }
    let Some(zone_start) = time.find(['Z', '+', '-']) else {
        return false;
    };
    let (time, zone) = time.split_at(zone_start);
    let valid_zone = zone == "Z"
        || (zone.len() == 6
            && zone.get(3..4) == Some(":")
            && number(zone.get(1..3), 2, 23).is_some()
            && number(zone.get(4..), 2, 59).is_some());
    let (whole, digits) = time.split_once('.').unwrap_or((time, "0"));
    valid_zone
        && whole.len() == 8
        && whole.get(2..3) == Some(":")
        && whole.get(5..6) == Some(":")
        && number(whole.get(..2), 2, 23).is_some()
        && number(whole.get(3..5), 2, 59).is_some()
        && number(whole.get(6..), 2, 59).is_some()
        && !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn number(text: Option<&str>, width: usize, max: u32) -> Option<u32> {
    let text = text?;
    if text.len() != width || !text.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|&value| value <= max)
}
