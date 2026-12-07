use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, SecondsFormat};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fmt::Write};

const MAX_ROWS: usize = 50_000;

pub(super) fn convert(value: &Value) -> Result<Option<Vec<Value>>, String> {
    let source = if let Some(rows) = value.as_array() {
        if rows
            .iter()
            .any(|row| row.get("id").is_some() || row.get("platChange").is_some())
        {
            return Ok(None);
        }
        if !rows
            .iter()
            .any(|row| field_name(row, DATE_FIELDS).is_some())
        {
            return Ok(None);
        }
        rows
    } else {
        let Some(rows) = field_name(value, &["tradehistory", "trades", "transactions"])
            .and_then(Value::as_array)
        else {
            return Ok(None);
        };
        rows
    };
    convert_rows(source).map(Some)
}

pub(super) fn convert_csv(bytes: &[u8]) -> Result<Vec<Value>, String> {
    let mut matched = None;
    for delimiter in [b',', b';', b'\t'] {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .trim(csv::Trim::All)
            .from_reader(bytes);
        let Ok(headers) = reader.headers().cloned() else {
            continue;
        };
        let header = Value::Object(
            headers
                .iter()
                .map(|name| (name.into(), Value::Null))
                .collect(),
        );
        if headers.len() < 2
            || field_name(&header, DATE_FIELDS).is_none()
            || !(field_name(&header, PLATINUM_FIELDS).is_some()
                || field_name(
                    &header,
                    &["item", "items", "itemname", "itemsgiven", "itemsreceived"],
                )
                .is_some())
        {
            continue;
        }
        if matched.is_some() {
            return Err("Le séparateur CSV est ambigu.".into());
        }
        if header
            .as_object()
            .is_some_and(|fields| fields.len() != headers.len())
        {
            return Err("Le CSV contient des en-têtes en double.".into());
        }
        let rows = reader
            .records()
            .take(MAX_ROWS + 1)
            .map(|record| {
                let Ok(record) = record else {
                    return Value::Null;
                };
                Value::Object(
                    headers
                        .iter()
                        .zip(record.iter())
                        .map(|(key, value)| (key.into(), Value::String(value.into())))
                        .collect(),
                )
            })
            .collect::<Vec<_>>();
        matched = Some(convert_rows(&rows)?);
    }
    matched.ok_or_else(|| "Les en-têtes de ce CSV d’échanges ne sont pas reconnus.".into())
}

const DATE_FIELDS: &[&str] = &["date", "tradedate", "datetime", "timestamp"];
const PLATINUM_FIELDS: &[&str] = &["platinum", "plat", "amount"];

fn convert_rows(source: &[Value]) -> Result<Vec<Value>, String> {
    if source.len() > MAX_ROWS {
        return Err("Cet export d’échanges dépasse 50 000 lignes.".into());
    }
    let mut occurrences = HashMap::new();
    Ok(source
        .iter()
        .map(|record| {
            let Some(mut trade) = normalize(record) else {
                return Value::Null;
            };
            let key = serde_json::to_string(&trade).expect("JSON trade is serializable");
            let occurrence = occurrences.entry(key.clone()).or_insert(0_u32);
            let mut digest = Sha256::new();
            digest.update(b"wfhelper-rust-gdpr-v1\0");
            digest.update(key.as_bytes());
            digest.update(occurrence.to_be_bytes());
            *occurrence += 1;
            let mut id = String::from("gdpr-");
            for byte in digest.finalize() {
                write!(id, "{byte:02x}").expect("writing to String cannot fail");
            }
            trade.insert("id".into(), json!(id));
            trade.insert("sourceRecordId".into(), json!(id));
            Value::Object(trade)
        })
        .collect())
}

fn field_name<'a>(record: &'a Value, aliases: &[&str]) -> Option<&'a Value> {
    let record = record.as_object()?;
    aliases.iter().find_map(|alias| {
        let mut matches = record.iter().filter(|(key, _)| {
            key.bytes()
                .filter(u8::is_ascii_alphanumeric)
                .map(|byte| byte.to_ascii_lowercase())
                .eq(alias.bytes())
        });
        let (_, value) = matches.next()?;
        matches.next().is_none().then_some(value)
    })
}

fn date(value: &Value) -> Option<String> {
    let raw = value.as_str()?.trim();
    if let Ok(parsed) = DateTime::parse_from_rfc3339(raw) {
        return Some(parsed.to_utc().to_rfc3339_opts(SecondsFormat::Millis, true));
    }
    let parsed = [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%d.%m.%Y %H:%M:%S",
    ]
    .iter()
    .find_map(|format| NaiveDateTime::parse_from_str(raw, format).ok())
    .or_else(|| {
        ["%Y-%m-%d", "%d.%m.%Y"]
            .iter()
            .find_map(|format| NaiveDate::parse_from_str(raw, format).ok())?
            .and_hms_opt(0, 0, 0)
    })?;
    let local = parsed.and_local_timezone(Local).single()?;
    Some(local.to_utc().to_rfc3339_opts(SecondsFormat::Millis, true))
}

fn signed_amount(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn text(value: &Value, max: usize) -> Option<&str> {
    let value = value.as_str()?.trim();
    (!value.is_empty() && value.chars().count() <= max && !value.chars().any(char::is_control))
        .then_some(value)
}

fn normalize(record: &Value) -> Option<Map<String, Value>> {
    let date = date(field_name(
        record,
        &["date", "tradedate", "datetime", "timestamp"],
    )?)?;
    let platinum = field_name(record, PLATINUM_FIELDS).map_or(Some(0), signed_amount)?;
    if platinum.unsigned_abs() > 10_000_000 {
        return None;
    }
    let kind = match field_name(record, &["type", "tradetype", "direction"])
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("sale" | "sell" | "vente") => "sale",
        Some("purchase" | "buy" | "achat") => "purchase",
        Some("trade" | "exchange" | "échange") => "trade",
        None if platinum > 0 => "sale",
        None if platinum < 0 => "purchase",
        None => "trade",
        _ => return None,
    };
    let mut items = Vec::new();
    for (fields, direction) in [
        (&["itemsgiven", "given", "sold"][..], "given"),
        (&["itemsreceived", "received", "bought"][..], "received"),
        (
            &["item", "items", "itemname"][..],
            match kind {
                "sale" => "given",
                "purchase" => "received",
                _ => "unknown",
            },
        ),
    ] {
        let Some(value) = field_name(record, fields) else {
            continue;
        };
        let values = value
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(value));
        for item in values {
            if item.is_null() || item.as_str().is_some_and(|name| name.trim().is_empty()) {
                continue;
            }
            let name = text(item, 160)
                .or_else(|| text(field_name(item, &["name", "displayname"])?, 160))?;
            let count = field_name(item, &["quantity", "count"])
                .or_else(|| {
                    (values.len() == 1)
                        .then(|| field_name(record, &["quantity", "count"]))
                        .flatten()
                })
                .map_or(Some(1), signed_amount)
                .filter(|count| (1..=9999).contains(count))?;
            items.push(json!({"displayName":name,"count":count,"direction":direction}));
            if items.len() > 12 {
                return None;
            }
        }
    }
    if items.is_empty() && platinum == 0 {
        return None;
    }
    let mut trade = json!({"date":date,"type":kind,"platChange":platinum.unsigned_abs(),
                          "items":items,"source":"gdpr"})
    .as_object()?
    .clone();
    if let Some(partner) =
        field_name(record, &["partner", "player", "trader"]).and_then(|value| text(value, 120))
    {
        trade.insert("partner".into(), json!(partner));
    }
    for (aliases, output) in [
        (&["credits"][..], "credits"),
        (&["tradetax", "tax"][..], "tradeTax"),
    ] {
        if let Some(value) = field_name(record, aliases) {
            let count =
                signed_amount(value).filter(|count| (0..=10_000_000_000).contains(count))?;
            trade.insert(output.into(), json!(count));
        }
    }
    Some(trade)
}
