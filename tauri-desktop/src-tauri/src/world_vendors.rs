use super::{currently_available, rows, text, time};
use crate::item_catalog;
use serde_json::{json, Value};

#[path = "adversary_vendors.rs"]
pub(crate) mod adversary;

fn named(entry: &Value) -> Option<String> {
    let source = text(&entry["item"]);
    let id = text(&entry["uniqueName"]).map(|raw| raw.replace("/Lotus/StoreItems/", "/Lotus/"));
    let known = id
        .as_deref()
        .map(item_catalog::name)
        .zip(id.as_deref())
        .filter(|(name, id)| *name != id.rsplit('/').next().unwrap_or(id));
    known.map(|(name, _)| name).or(source).map(str::to_owned)
}

pub(super) fn snapshot(payload: &Value, now: i64) -> Value {
    let darvo: Vec<_> = rows(&payload["dailyDeals"])
        .filter_map(|entry| {
            let end = time(&entry["expiry"]).filter(|_| currently_available(entry, now))?;
            let total = entry["total"].as_u64();
            let sold = entry["sold"].as_u64();
            Some(json!({
                "name": named(entry)?, "end": end,
                "originalPrice": entry["originalPrice"].as_u64(),
                "salePrice": entry["salePrice"].as_u64(),
                "discount": entry["discount"].as_u64().filter(|value| *value <= 100),
                "remainingStock": total.zip(sold).and_then(|(total, sold)| total.checked_sub(sold)),
            }))
        })
        .collect();
    let vault = &payload["vaultTrader"];
    let varzia = time(&vault["activation"])
        .zip(time(&vault["expiry"]))
        .filter(|(start, end)| start < end && now < *end)
        .map(|(start, end)| {
            let offerings: Vec<_> = rows(&vault["inventory"])
                .take(500)
                .filter_map(|entry| {
                    // In this vendor's feed the generic PrimePrice and RegularPrice
                    // fields correspond to Regal Aya and Aya respectively.
                    Some(
                        json!({"name": named(entry)?, "aya": entry["credits"].as_u64(),
                    "regalAya": entry["ducats"].as_u64()}),
                    )
                })
                .collect();
            let next: Vec<_> = rows(&vault["schedule"])
                .filter_map(|entry| {
                    let expiry = time(&entry["expiry"]).filter(|expiry| *expiry > end)?;
                    Some(json!({"name": named(entry)?, "end": expiry}))
                })
                .collect();
            json!({"start": start, "end": end, "location": text(&vault["location"]),
                "offerings": offerings, "announced": next})
        });
    let steel = &payload["steelPath"];
    let current = &steel["currentReward"];
    let reward =
        |row: &Value| Some(json!({"name": text(&row["name"])?, "cost": row["cost"].as_u64()}));
    let active = currently_available(steel, now);
    let next = if active { upcoming(steel) } else { Vec::new() };
    let permanent: Vec<_> = rows(&steel["evergreens"]).filter_map(reward).collect();
    let teshin = json!({
        "current": if active { reward(current) } else { None },
        "end": time(&steel["expiry"]).filter(|_| active),
        "next": next, "permanent": permanent,
    });
    let (tenet_end, coda_end) = adversary::windows(now);
    json!({
        "darvo": darvo, "varzia": varzia, "teshin": teshin,
        "adversary": {"tenet": {"end": tenet_end}, "coda": {"end": coda_end}},
    })
}

fn upcoming(steel: &Value) -> Vec<Value> {
    let current = &steel["currentReward"];
    let Some(rotation) = steel["rotation"].as_array().filter(|rows| rows.len() <= 52) else {
        return Vec::new();
    };
    let mut matching = rotation.iter().enumerate().filter(|(_, row)| {
        text(&row["name"]).is_some()
            && row["name"] == current["name"]
            && row["cost"] == current["cost"]
    });
    let (Some((index, _)), None) = (matching.next(), matching.next()) else {
        return Vec::new();
    };
    (1..rotation.len())
        .filter_map(|offset| {
            let row = &rotation[(index + offset) % rotation.len()];
            Some(json!({"name": text(&row["name"])?, "cost": row["cost"].as_u64(), "week": offset}))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_window_is_required_for_future_cycle_and_bad_stock_stays_unknown() {
        let now = wfhelper_rust::world::parse_time("2026-12-06T10:00:00Z").unwrap();
        let mut payload = json!({
            "dailyDeals": [{"item":"Offer","expiry":"2026-12-06T19:00:00Z","total":10,"sold":11}],
            "vaultTrader": {"activation":"2026-11-26T19:00:00Z","expiry":"2027-01-07T19:20:00Z",
                "inventory":[{"item":"Relic","credits":1},{"item":"Pack","ducats":6}],
                "schedule":[{"item":"Current","expiry":"2027-01-07T19:20:00Z"},
                    {"item":"Next","expiry":"2027-02-04T19:00:00Z"}]},
            "steelPath":{"expiry":"2026-12-07T00:00:00Z","currentReward":{"name":"B","cost":75},
                "rotation":[{"name":"A","cost":50},{"name":"B","cost":75},{"name":"C","cost":90}]}
        });
        let result = snapshot(&payload, now);
        assert!(result["darvo"][0]["remainingStock"].is_null());
        assert_eq!(result["varzia"]["offerings"][0]["aya"], 1);
        assert_eq!(result["varzia"]["offerings"][1]["regalAya"], 6);
        assert_eq!(result["varzia"]["announced"][0]["name"], "Next");
        assert_eq!(result["teshin"]["next"][0]["name"], "C");
        assert_eq!(result["teshin"]["next"][1]["name"], "A");
        payload["steelPath"]["expiry"] = json!("2026-12-06T09:00:00Z");
        assert!(snapshot(&payload, now)["teshin"]["next"]
            .as_array()
            .unwrap()
            .is_empty());
    }
}
