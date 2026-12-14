use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use wfhelper_rust::foundry::iso_timestamp_ms;

const WINDOW_MS: i64 = 48 * 60 * 60 * 1000;
const OUTLIER_FACTOR: f64 = 10.0;

pub(super) struct ClosedAverage {
    pub average: f64,
    pub last_sale_ms: i64,
    pub valid_until_ms: i64,
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|value| value.is_finite())
}

fn bucket_rank(row: &Value) -> Option<Option<u8>> {
    let rank = if row["mod_rank"].is_null() {
        &row["rank"]
    } else {
        &row["mod_rank"]
    };
    if rank.is_null() {
        return Some(None);
    }
    let value = number(rank)?;
    (0.0..1.0).contains(&value).then_some(Some(0))
}

fn sell_or_unspecified(row: &Value) -> bool {
    row["order_type"].is_null() || row["order_type"].as_str() == Some("sell")
}

fn timestamp(row: &Value) -> Option<i64> {
    iso_timestamp_ms(row["datetime"].as_str()?)
}

fn hours(value: &Value) -> Option<&Vec<Value>> {
    let rows = &value["48hours"];
    if rows.is_null() {
        value["48_hours"].as_array()
    } else {
        rows.as_array()
    }
}

#[derive(Serialize)]
pub(crate) struct ClosedHistory {
    hours_48: Vec<HistoryPoint>,
    days_90: Vec<HistoryPoint>,
}

#[derive(Serialize)]
struct HistoryPoint {
    time: i64,
    rank: Option<u16>,
    median: f64,
    moving_average: Option<f64>,
    average_price: Option<f64>,
    candle: Option<[f64; 4]>,
    channel: Option<[f64; 2]>,
    volume: Option<f64>,
}

pub(super) fn closed_history(payload: &Value, now: i64) -> Result<ClosedHistory, &'static str> {
    let closed = &payload["payload"]["statistics_closed"];
    let parse = |rows: &[Value], span: i64| {
        let mut points = BTreeMap::new();
        let start = now.saturating_sub(span);
        for row in rows.iter().filter(|row| sell_or_unspecified(row)) {
            let Some(point) = (|| {
                let time = timestamp(row).filter(|time| (start..=now).contains(time))?;
                let raw_rank = if row["mod_rank"].is_null() {
                    &row["rank"]
                } else {
                    &row["mod_rank"]
                };
                let rank = if raw_rank.is_null() {
                    None
                } else {
                    let value = number(raw_rank)?;
                    if value.fract() != 0.0 || !(0.0..=f64::from(u16::MAX)).contains(&value) {
                        return None;
                    }
                    Some(value as u16)
                };
                let price = |key: &str| number(&row[key]).filter(|v| *v >= 0.0);
                let candle = (|| {
                    let open = price("open_price")?;
                    let close = price("closed_price")?;
                    let low = price("min_price")?;
                    let high = price("max_price")?;
                    (low <= open.min(close) && high >= open.max(close))
                        .then_some([open, close, low, high])
                })();
                let channel = price("donch_bot").zip(price("donch_top"))
                    .and_then(|(low, high)| (low <= high).then_some([low, high]));
                Some(HistoryPoint {
                    time,
                    rank,
                    candle,
                    channel,
                    median: number(&row["median"]).filter(|price| *price > 0.0)?,
                    moving_average: price("moving_avg"),
                    average_price: price("avg_price"),
                    volume: number(&row["volume"]).filter(|volume| *volume >= 0.0),
                })
            })() else {
                continue;
            };
            points.insert((point.time, point.rank), point);
        }
        points.into_values().collect()
    };
    let invalid = "Format de l’historique des ventes inattendu.";
    Ok(ClosedHistory {
        hours_48: parse(hours(closed).ok_or(invalid)?, WINDOW_MS),
        days_90: parse(
            closed["90days"].as_array().ok_or(invalid)?,
            90 * 24 * 60 * 60 * 1000,
        ),
    })
}

fn reference_median(rows: &[Value], keep: impl Fn(&Value) -> bool) -> Option<f64> {
    let mut prices: Vec<_> = rows
        .iter()
        .filter(|row| keep(row) && bucket_rank(row).is_some())
        .filter_map(|row| number(&row["median"]).filter(|price| *price > 0.0))
        .collect();
    prices.sort_unstable_by(f64::total_cmp);
    let middle = prices.len() / 2;
    let right = *prices.get(middle)?;
    Some(if prices.len() % 2 == 0 {
        (prices[middle - 1] + right) / 2.0
    } else {
        right
    })
}

pub(super) fn closed_average(
    payload: &Value,
    now_ms: i64,
) -> Result<Option<ClosedAverage>, &'static str> {
    let payload = &payload["payload"];
    let closed = &payload["statistics_closed"];
    let rows = hours(closed).ok_or("Format des statistiques de vente inattendu.")?;
    let window_start = now_ms.saturating_sub(WINDOW_MS);
    let mut samples = BTreeMap::new();
    for row in rows.iter().filter(|row| sell_or_unspecified(row)) {
        let Some((time, rank, price, volume)) = (|| {
            Some((
                timestamp(row)?,
                bucket_rank(row)?,
                number(&row["wa_price"])?,
                number(&row["volume"])?,
            ))
        })() else {
            continue;
        };
        if (window_start..=now_ms).contains(&time) && price > 0.0 && volume > 0.0 {
            samples.insert((time, rank), (price, volume));
        }
    }
    if samples.is_empty() {
        return Ok(None);
    }
    let reference = hours(&payload["statistics_live"])
        .and_then(|rows| reference_median(rows, |row| row["order_type"].as_str() == Some("sell")))
        .or_else(|| {
            reference_median(closed["90days"].as_array()?, |row| {
                sell_or_unspecified(row) && timestamp(row).is_some_and(|time| time < window_start)
            })
        });
    let (mut value, mut total_volume, mut last_sale_ms, mut first_sale_ms) =
        (0.0, 0.0, 0, i64::MAX);
    for ((time, _), (price, volume)) in samples {
        if reference.is_some_and(|reference| price > reference * OUTLIER_FACTOR) {
            continue;
        }
        value += price * volume;
        total_volume += volume;
        last_sale_ms = last_sale_ms.max(time);
        first_sale_ms = first_sale_ms.min(time);
    }
    let average = (value / total_volume).round();
    Ok(
        (average.is_finite() && average > 0.0).then_some(ClosedAverage {
            average,
            last_sale_ms,
            valid_until_ms: first_sale_ms.saturating_add(WINDOW_MS),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn time(value: &str) -> i64 {
        wfhelper_rust::foundry::iso_timestamp_ms(value).unwrap()
    }

    #[test]
    fn history_keeps_periods_and_ranks_separate_and_rejects_live_and_future_rows() {
        let payload = json!({"payload": {
            "statistics_live": {"48hours": [{"datetime":"2026-12-06T09:00:00Z","median":999}]},
            "statistics_closed": {
                "48hours": [
                    {"datetime":"2026-12-06T09:00:00Z","median":40,"mod_rank":10,"volume":3,"moving_avg":"39.25","avg_price":44,
                     "open_price":43,"closed_price":"39","min_price":37,"max_price":45,"donch_bot":32,"donch_top":50},
                    {"datetime":"2026-12-06T08:00:00Z","median":"12","mod_rank":0,"volume":2,"moving_avg":-1,"avg_price":"NaN",
                     "open_price":10,"closed_price":15,"min_price":11,"max_price":16,"donch_top":50},
                    {"datetime":"2026-12-06T09:00:00Z","median":18,"mod_rank":0,"order_type":"sell"},
                    {"datetime":"2026-12-06T09:00:00Z","median":80,"mod_rank":0,"order_type":"buy"},
                    {"datetime":"2026-12-06T11:00:00Z","median":500},
                    {"datetime":"2026-12-06T07:00:00Z","median":20,"mod_rank":0.5}
                ],
                "90days": [{"datetime":"2026-11-07T00:00:00Z","median":23,"mod_rank":10}]
            }
        }});
        let history = closed_history(&payload, time("2026-12-06T10:00:00Z")).unwrap();
        let observations = history
            .hours_48
            .iter()
            .map(|row| (row.rank, row.median, row.volume))
            .collect::<Vec<_>>();
        assert_eq!(
            observations,
            [
                (Some(0), 12.0, Some(2.0)),
                (Some(0), 18.0, None),
                (Some(10), 40.0, Some(3.0))
            ]
        );
        assert_eq!(history.days_90[0].median, 23.0);
        assert_eq!(history.hours_48[0].moving_average, None);
        assert_eq!(history.hours_48[0].average_price, None);
        assert_eq!(history.hours_48[2].moving_average, Some(39.25));
        assert_eq!(history.hours_48[2].average_price, Some(44.0));
        assert_eq!(history.hours_48[2].candle, Some([43.0, 39.0, 37.0, 45.0]));
        assert_eq!(history.hours_48[2].channel, Some([32.0, 50.0]));
        assert_eq!(history.hours_48[0].candle, None);
        assert_eq!(history.hours_48[0].channel, None);
        assert_eq!(history.days_90[0].rank, Some(10));
        assert!(
            closed_history(&json!({"payload":{"statistics_closed":{"48hours":[]}}}), 0).is_err()
        );
    }

    #[test]
    fn purchase_price_weights_closed_trade_volume_instead_of_using_the_live_ask() {
        let payload = json!({"payload": {
            "statistics_live": {"48hours": [{"order_type":"sell","median":5}]},
            "statistics_closed": {"48hours": [
                {"datetime":"2026-12-06T08:00:00Z","wa_price":10,"volume":3},
                {"datetime":"2026-12-06T09:00:00Z","wa_price":30,"volume":1}
            ]}
        }});
        let average = closed_average(&payload, time("2026-12-06T10:00:00Z"))
            .unwrap()
            .unwrap();
        assert_eq!(average.average, 15.0);
    }

    #[test]
    fn weights_eligible_unique_closed_buckets_and_prefers_live_reference() {
        let payload = json!({"payload": {
            "statistics_live": {"48hours": [
                {"order_type": "sell", "median": 10},
                {"order_type": "buy", "median": 1},
                {"order_type": "sell", "mod_rank": 5, "median": 1}
            ]},
            "statistics_closed": {"48_hours": [
                {"datetime": "2026-12-04T10:00:00Z", "wa_price": 99, "volume": 2},
                {"datetime": "2026-12-04T10:00:00Z", "wa_price": 10, "volume": 2},
                {"datetime": "2026-12-06T09:00:00+00:00", "wa_price": "20", "volume": 8, "rank": 0},
                {"datetime": "2026-12-06T09:05:00Z", "wa_price": 101, "volume": 100},
                {"datetime": "2026-12-06T09:15:00Z", "wa_price": 80, "volume": 100, "order_type": "buy"},
                {"datetime": "2026-12-06T09:20:00Z", "wa_price": 80, "volume": 100, "mod_rank": 4},
                {"datetime": "2026-12-06T09:25:00Z", "wa_price": 7, "volume": 100, "rank": false},
                {"datetime": "2026-12-06T10:00:01Z", "wa_price": 80, "volume": 100},
                {"datetime": "2026-12-04T09:59:59Z", "wa_price": 80, "volume": 100}
            ], "90days": [
                {"datetime": "2026-12-03T00:00:00Z", "median": 1}
            ]}
        }});
        let result = closed_average(&payload, time("2026-12-06T10:00:00Z"))
            .unwrap()
            .unwrap();
        assert_eq!(result.average, 18.0);
        assert_eq!(result.last_sale_ms, time("2026-12-06T09:00:00Z"));
        assert_eq!(result.valid_until_ms, time("2026-12-06T10:00:00Z"));
    }

    #[test]
    fn uses_pre_window_reference_and_separates_empty_from_invalid_feed() {
        let now = time("2026-12-06T10:00:00Z");
        let payload = json!({"payload": {"statistics_closed": {
            "48hours": [{"datetime": "2026-12-06T09:00:00Z", "wa_price": 21, "volume": 2}],
            "90days": [
                {"datetime": "2026-12-03T00:00:00Z", "median": 2},
                {"datetime": "2026-12-06T00:00:00Z", "median": 50}
            ]
        }}});
        assert!(closed_average(&payload, now).unwrap().is_none());
        assert!(closed_average(
            &json!({"payload":{"statistics_closed":{"48hours":[]}}}),
            now
        )
        .unwrap()
        .is_none());
        assert!(closed_average(
            &json!({"payload":{"statistics_closed":{"48hours":{}}}}),
            now
        )
        .is_err());
    }
}
