#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preserves_separate_jobs_and_computes_readiness_at_the_deadline() {
        let inventory = json!({"PendingRecipes": [
            {"ItemType": "/Lotus/Recipes/A", "CompletionDate": {"$date": {"$numberLong": "1710000000000"}}},
            {"ItemType": "/Lotus/Recipes/A", "CompletionDate": "not-a-date"},
            {"ItemType": "", "CompletionDate": 1710000000000_i64}
        ]});
        let orders = pending_orders(&inventory);
        assert_eq!(orders.len(), 2);
        assert_eq!(orders[0].blueprint, orders[1].blueprint);
        assert_eq!(orders[0].deadline_ms, Some(1_710_000_000_000));
        assert_eq!(
            orders[0].status(1_709_999_999_999),
            DeadlineStatus::Building
        );
        assert_eq!(orders[0].status(1_710_000_000_000), DeadlineStatus::Ready);
        assert_eq!(orders[1].status(1_710_000_000_000), DeadlineStatus::Unknown);
    }

    #[test]
    fn reads_dates_with_a_time_zone_and_leaves_invalid_calendar_dates_unknown() {
        let inventory = json!({"PendingRecipes": [
            {"ItemType": "A", "CompletionDate": {"$date": "2024-03-09T17:00:00.125+01:00"}},
            {"ItemType": "B", "CompletionDate": "2025-02-29T16:00:00Z"},
            {"ItemType": "C", "CompletionDate": {"$date": 1710000000000_i64}}
        ]});
        let orders = pending_orders(&inventory);
        assert_eq!(orders[0].deadline_ms, Some(1_710_000_000_125));
        assert_eq!(orders[1].deadline_ms, None);
        assert_eq!(orders[2].deadline_ms, Some(1_710_000_000_000));
    }
}
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingOrder {
    pub blueprint: String,
    pub deadline_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeadlineStatus {
    Building,
    Ready,
    Unknown,
}

impl PendingOrder {
    pub fn status(&self, now_ms: i64) -> DeadlineStatus {
        match self.deadline_ms {
            Some(deadline) if deadline <= now_ms => DeadlineStatus::Ready,
            Some(_) => DeadlineStatus::Building,
            None => DeadlineStatus::Unknown,
        }
    }
}

pub fn pending_orders(snapshot: &Value) -> Vec<PendingOrder> {
    snapshot["PendingRecipes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let blueprint = entry["ItemType"]
                .as_str()
                .filter(|id| !id.trim().is_empty())?;
            Some(PendingOrder {
                blueprint: blueprint.to_owned(),
                deadline_ms: deadline_ms(&entry["CompletionDate"]),
            })
        })
        .collect()
}

fn deadline_ms(value: &Value) -> Option<i64> {
    let value = value.get("$date").unwrap_or(value);
    if let Some(long) = value.get("$numberLong") {
        return long.as_i64().or_else(|| long.as_str()?.parse().ok());
    }
    value.as_i64().or_else(|| iso_timestamp_ms(value.as_str()?))
}

/// Read an ISO timestamp with an explicit zone. Dates lacking a zone cannot
/// reliably predict readiness across machines.
pub fn iso_timestamp_ms(text: &str) -> Option<i64> {
    let (date, time) = text.split_once('T')?;
    let (year, rest) = date.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    let year = digits(year, 4)?;
    let month = digits(month, 2)?;
    let day = digits(day, 2)?;
    let leap = |year: i64| year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let months = [
        31,
        28 + i64::from(leap(year)),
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
    if year < 1 || !(1..=12).contains(&month) || !(1..=months[month as usize - 1]).contains(&day) {
        return None;
    }
    let zone_start = time.find(['Z', '+', '-'])?;
    let (time, zone) = time.split_at(zone_start);
    let offset_minutes = if zone == "Z" {
        0
    } else {
        let sign = if zone.starts_with('+') { 1 } else { -1 };
        let (hours, minutes) = zone.get(1..)?.split_once(':')?;
        sign * (bounded_digits(hours, 23)? * 60 + bounded_digits(minutes, 59)?)
    };
    let (whole, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let (hours, rest) = whole.split_once(':')?;
    let (minutes, seconds) = rest.split_once(':')?;
    let time_ms =
        ((bounded_digits(hours, 23)? * 60 + bounded_digits(minutes, 59)? - offset_minutes) * 60
            + bounded_digits(seconds, 59)?)
            * 1000;
    if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let width = fraction.len().min(3);
    let fraction_ms = digits(fraction.get(..width)?, width)? * 10_i64.pow(3 - width as u32);
    let days_before_year = |year: i64| {
        let previous = year - 1;
        365 * previous + previous / 4 - previous / 100 + previous / 400
    };
    let days = days_before_year(year) - days_before_year(1970)
        + months[..month as usize - 1].iter().sum::<i64>()
        + day
        - 1;
    Some(days * 86_400_000 + time_ms + fraction_ms)
}

fn digits(text: &str, width: usize) -> Option<i64> {
    (text.len() == width && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn bounded_digits(text: &str, max: i64) -> Option<i64> {
    digits(text, 2).filter(|&value| value <= max)
}
