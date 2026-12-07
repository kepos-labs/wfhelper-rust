use super::{baro, rows, text};
use crate::{item_catalog, mastery_view::{MASTERABLE_IDS, OFFLINE_INCARNON_CATALOG}};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use wfhelper_rust::incarnon::{self, IncarnonKind, CIRCUIT_ROTATION};

// Same weekly groups as the normal Circuit in WFHelper 2.1.1.
const NORMAL: [[&str; 3]; 11] = [
    ["Excalibur", "Trinity", "Ember"],
    ["Loki", "Mag", "Rhino"],
    ["Ash", "Frost", "Nyx"],
    ["Saryn", "Vauban", "Nova"],
    ["Nekros", "Valkyr", "Oberon"],
    ["Hydroid", "Mirage", "Limbo"],
    ["Mesa", "Chroma", "Atlas"],
    ["Ivara", "Inaros", "Titania"],
    ["Nidus", "Octavia", "Harrow"],
    ["Gara", "Khora", "Revenant"],
    ["Garuda", "Baruuk", "Hildryn"],
];

pub(super) fn plan(payload: &Value, snapshot: Option<&Value>) -> Value {
    let source = &payload["duviriCycle"]["choices"];
    let mut normal = forecast(&NORMAL, &choices(source, "normal", "EXC_NORMAL"));
    let mut steel = forecast(&CIRCUIT_ROTATION, &choices(source, "hard", "EXC_HARD"));
    let stock = baro::stock(snapshot);
    let visible_normal = rows(&normal["current"]).filter_map(text);
    normal["rewards"] = Value::Array(visible_normal.map(|name| {
        let search = key(name);
        let mut matches = MASTERABLE_IDS.lines().filter(|id|
            id.starts_with("/Lotus/Powersuits/") && key(item_catalog::name(id)) == search);
        let id = matches.next().filter(|_| matches.next().is_none());
        let meta = id.map(item_catalog::presentation);
        json!({
            "name": name, "id": id, "masterable": id.is_some(),
            "image": meta.as_ref().and_then(|item| item.image.as_deref()),
            "fallbackImage": meta.as_ref().and_then(|item| item.fallback_image.as_deref()),
            "owned": id.and_then(|id| {
                let held = stock.owns(id);
                held.filter(|&owned| owned || snapshot.is_some_and(|value| value["Suits"].is_array()))
            }),
        })
    }).collect());

    let snapshot = snapshot.unwrap_or(&Value::Null);
    let catalog = &*OFFLINE_INCARNON_CATALOG;
    let current = rows(&steel["current"]).filter_map(text).collect::<Vec<_>>();
    let projected = if current.is_empty() { Vec::new() } else { incarnon::project(snapshot, Some(catalog), &current) };
    let complete = ["MiscItems", "LongGuns", "Pistols", "Melee"].iter()
        .all(|column| snapshot[*column].is_array());
    steel["rewards"] = Value::Array(current.into_iter().map(|name| {
        let search = key(name);
        let state = projected.iter().find(|row| row.kind == IncarnonKind::Genesis && key(&row.name) == search);
        let id = catalog.as_object().and_then(|items| items.iter().find_map(|(id, entry)| {
            let base = text(&entry["name"])?.strip_suffix(" Incarnon Genesis")?;
            (key(base) == search).then_some(id.as_str())
        }));
        let meta = id.map(item_catalog::presentation);
        let owned = state.and_then(|row| {
            if row.unlocked || row.adapter_count > 0 { Some(true) }
            else if complete && row.ownership_known { Some(false) }
            else { None }
        });
        json!({
            "name": name, "id": id, "masterable": false, "owned": owned,
            "image": meta.as_ref().and_then(|item| item.image.as_deref()),
            "fallbackImage": meta.as_ref().and_then(|item| item.fallback_image.as_deref()),
        })
    }).collect());
    json!({ "normal": normal, "steel": steel })
}

fn choices<'a>(value: &'a Value, category: &str, category_key: &str) -> Vec<&'a str> {
    rows(value)
        .find(|row| row["category"] == category || row["categoryKey"] == category_key)
        .into_iter()
        .flat_map(|row| rows(&row["choices"]).filter_map(text))
        .take(20)
        .collect()
}

fn key(name: &str) -> String {
    name.to_ascii_lowercase()
        .replace('&', "and")
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect()
}

fn forecast<const N: usize>(rotation: &[[&str; N]], choices: &[&str]) -> Value {
    let live: BTreeSet<_> = choices.iter().map(|name| key(name)).collect();
    let mut matched = rotation
        .iter()
        .enumerate()
        .filter(|(_, group)| group.iter().map(|name| key(name)).collect::<BTreeSet<_>>() == live);
    let weeks = match (matched.next(), matched.next()) {
        (Some((index, _)), None) if choices.len() == N => (0..rotation.len())
            .map(|offset| json!(rotation[(index + offset) % rotation.len()].as_slice()))
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    json!({ "current": weeks.first().cloned().unwrap_or_else(|| json!(choices)), "weeks": weeks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circuit_checks_owned_adapters_again_after_the_inventory_changes() {
        // WFHelper 06fa6897: tests/fixtures/world/circuitFixture.ts and
        // tests/renderer/lib/worldCircuitIndex.test.ts. Use canonical catalogue IDs.
        let payload = json!({"duviriCycle":{"choices":[
            {"category":"hard","choices":["Torid","Lato","Boltor"]}
        ]}});
        let torid = "/Lotus/Types/Items/MiscItems/IncarnonAdapters/Primary/ToridIncarnonUnlocker";
        let lato = "/Lotus/Types/Items/MiscItems/IncarnonAdapters/Secondary/LatoIncarnonUnlocker";
        let boltor = "/Lotus/Types/Items/MiscItems/IncarnonAdapters/Primary/BoltorIncarnonUnlocker";
        let telos = "/Lotus/Weapons/Syndicates/ArbitersOfHexis/LongGuns/AHBoltor";
        let snapshot = |features, adapters| json!({
            "LongGuns":[{"ItemType":telos,"Features":features}],
            "Pistols":[], "Melee":[], "MiscItems":adapters,
        });
        let before = plan(&payload, Some(&snapshot(545, [
            json!({"ItemType":torid,"ItemCount":2}),
        ])));
        let after = plan(&payload, Some(&snapshot(33, [
            json!({"ItemType":lato,"ItemCount":1}),
        ])));
        let ownership = |result: &Value| rows(&result["steel"]["rewards"])
            .map(|reward| json!([reward["id"], reward["owned"]])).collect::<Vec<_>>();
        assert_eq!(ownership(&before), [json!([torid,true]), json!([lato,false]), json!([boltor,true])]);
        assert_eq!(ownership(&after), [json!([torid,false]), json!([lato,true]), json!([boltor,false])]);
        assert!(after["steel"]["weeks"].as_array().unwrap().is_empty());
    }

    #[test]
    fn exact_live_groups_unlock_next_weeks_even_with_feed_aliases() {
        let data = json!({"duviriCycle":{"choices":[
            {"category":"normal","choices":["Garuda","Hildryn","Baruuk"]},
            {"categoryKey":"EXC_HARD","choices":["Atomos","Miter","DualToxocyst","Torid","DualIchor"]}
        ]}});
        let result = plan(&data, None);
        assert_eq!(
            result["normal"]["weeks"][1],
            json!(["Excalibur", "Trinity", "Ember"])
        );
        assert_eq!(result["steel"]["current"][1], "Dual Toxocyst");
        assert_eq!(result["steel"]["weeks"][1][0], "Ack & Brunt");
        let choices = &result["steel"]["rewards"];
        assert!(choices[0]["owned"].is_null());
        let snapshot = json!({
            "LongGuns": [], "Pistols": [], "Melee": [],
            "MiscItems": [{"ItemType":"/Lotus/Types/Items/MiscItems/IncarnonAdapters/Primary/ToridIncarnonUnlocker","ItemCount":1}],
        });
        let result = plan(&data, Some(&snapshot));
        let torid = rows(&result["steel"]["rewards"]).find(|reward| reward["name"] == "Torid").unwrap();
        assert_eq!(torid["owned"], true);
        let atomos = rows(&result["steel"]["rewards"]).find(|reward| reward["name"] == "Atomos").unwrap();
        assert_eq!(atomos["owned"], false);
        assert!(result["normal"]["rewards"][0]["id"].is_string());
        let partial = forecast(&CIRCUIT_ROTATION, &["Torid", "Atomos", "Miter"]);
        assert_eq!(partial["current"], json!(["Torid", "Atomos", "Miter"]));
        assert!(partial["weeks"].as_array().unwrap().is_empty());
    }
}
