use super::{rows, text, time, vendors::canonical_id};
use crate::item_catalog;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn window(entry: &Value, now: i64) -> Option<(i64, i64)> {
    let start = time(&entry["activation"])?;
    let end = time(&entry["expiry"])?;
    (start..end).contains(&now).then_some((start, end))
}

fn descendia(entry: &Value, now: i64) -> Option<Value> {
    let (start, end) = window(entry, now)?;
    let mut floors = BTreeMap::new();
    for row in rows(&entry["challenges"]).take(100) {
        let Some(index) = row["index"]
            .as_u64()
            .filter(|index| (1..=21).contains(index))
        else {
            continue;
        };
        let Some(challenge) = text(&row["challenge"]) else {
            continue;
        };
        floors
            .entry(index)
            .or_insert_with(|| json!({"index": index, "challenge": challenge}));
    }
    Some(json!({
        "id":"descendia", "name":"Descendia", "start":start, "end":end,
        "floors":floors.into_values().collect::<Vec<_>>(),
    }))
}

fn calendar(entry: &Value, now: i64) -> Option<Value> {
    let (start, end) = window(entry, now)?;
    let mut days = BTreeMap::<i64, Vec<Value>>::new();
    for day in rows(&entry["days"]).take(366) {
        let Some(date) = time(&day["date"]) else {
            continue;
        };
        let events = rows(&day["events"]).take(20).filter_map(|row| {
            let (kind, title, description) = match text(&row["type"])? {
                "To Do" => (
                    "challenge",
                    text(&row["challenge"]["title"])?,
                    text(&row["challenge"]["description"]),
                ),
                "Override" => (
                    "upgrade",
                    text(&row["upgrade"]["title"])?,
                    text(&row["upgrade"]["description"]),
                ),
                "Big Prize!" => ("reward", text(&row["reward"])?, None),
                _ => return None,
            };
            let mut event = json!({"kind":kind,"title":title,"description":description});
            if kind == "reward" {
                // WFCD DayEvent carries the raw reward path separately from its translated title.
                let id = text(&row["uniqueName"])
                    .filter(|id| {
                        id.starts_with("/Lotus/")
                            && id.len() <= 500
                            && !id.chars().any(char::is_control)
                    })
                    .map(canonical_id)
                    .filter(|id| item_catalog::contains(id));
                if let Some(id) = id {
                    let item = item_catalog::presentation(&id);
                    event["item"] = json!({
                        "id":id,"name":title,"image":item.image,"fallbackImage":item.fallback_image,
                    });
                }
            }
            Some(event)
        });
        days.entry(date).or_default().extend(events);
    }
    let days = days
        .into_iter()
        .filter(|(_, events)| !events.is_empty())
        .map(|(date, events)| json!({"date":date,"events":events}))
        .collect::<Vec<_>>();
    Some(json!({
        "id":"calendar1999", "name":"Calendrier 1999", "start":start, "end":end,
        "season":text(&entry["season"]), "days":days,
    }))
}

pub(super) fn project(payload: &Value, now: i64) -> Vec<Value> {
    [
        descendia(&payload["descendia"], now),
        calendar(&payload["calendar"], now),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_rewards_use_source_identity_and_leave_label_only_rewards_unlinked() {
        let payload = json!({"calendar":{
            "activation":"2026-08-24T00:00:00Z", "expiry":"2026-08-31T00:00:00Z",
            "days":[{"date":"1999-08-28T00:00:00Z","events":[
                {"type":"Big Prize!","reward":"Primary Arcane Adapter","uniqueName":"/Lotus/StoreItems/Types/Items/MiscItems/WeaponPrimaryArcaneUnlocker"},
                {"type":"Big Prize!","reward":"Primary Arcane Adapter"},
                {"type":"Big Prize!","reward":"Mystery reward","uniqueName":"/Lotus/Types/Items/UnknownCalendarReward"}
            ]}]
        }});
        let now = time(&payload["calendar"]["activation"]).unwrap();
        let data = project(&payload, now);
        let events = &data[0]["days"][0]["events"];
        assert_eq!(
            events[0]["item"]["id"],
            "/Lotus/Types/Items/MiscItems/WeaponPrimaryArcaneUnlocker"
        );
        assert!(events[0]["item"]["image"].is_string());
        assert!(events[1]["item"].is_null());
        assert!(events[2]["item"].is_null());
        assert_eq!(events[1]["title"], "Primary Arcane Adapter");
        assert_eq!(events[2]["title"], "Mystery reward");
    }

    #[test]
    fn weekly_windows_order_floors_and_preserve_same_day_choices() {
        let root = json!({
            "descendia":{"activation":"2026-11-30T00:00:00Z","expiry":"2026-12-07T00:00:00Z","challenges":[
                {"index":21,"challenge":"Devil"},{"index":1,"challenge":"Security Spin"},
                {"index":1,"challenge":"Duplicate"},{"index":22,"challenge":"Invalid"}]},
            "calendar":{"activation":"2026-11-30T00:00:00Z","expiry":"2026-12-07T00:00:00Z",
                "season":"Summer","days":[{"date":"1999-07-08T00:00:00Z","events":[
                    {"type":"Big Prize!","reward":"Affinity Booster"},
                    {"type":"Big Prize!","reward":"Orokin Catalyst Blueprint"},
                    {"type":"Unrecognized","reward":"Ignored"}]},
                    {"date":"1999-07-04T00:00:00Z","events":[{"type":"To Do","challenge":{"title":"Null and Void","description":"Kill 100 Techrot"}}]}]}
        });
        let start = time(&root["descendia"]["activation"]).unwrap();
        let end = time(&root["descendia"]["expiry"]).unwrap();
        assert!(project(&root, start - 1).is_empty());
        let data = project(&root, start);
        assert_eq!(
            data[0]["floors"],
            json!([{"index":1,"challenge":"Security Spin"},{"index":21,"challenge":"Devil"}])
        );
        assert_eq!(
            data[1]["days"][0]["events"][0]["description"],
            "Kill 100 Techrot"
        );
        assert_eq!(data[1]["days"][1]["events"].as_array().unwrap().len(), 2);
        assert_eq!(data[1]["season"], "Summer");
        assert!(project(&root, end).is_empty());
    }
}
