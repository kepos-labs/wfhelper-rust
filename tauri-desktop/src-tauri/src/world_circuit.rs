use super::{rows, text};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use wfhelper_rust::incarnon::CIRCUIT_ROTATION;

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

pub(super) fn plan(payload: &Value) -> Value {
    let source = &payload["duviriCycle"]["choices"];
    json!({
        "normal": forecast(&NORMAL, &choices(source, "normal", "EXC_NORMAL")),
        "steel": forecast(&CIRCUIT_ROTATION, &choices(source, "hard", "EXC_HARD")),
    })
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
    fn exact_live_groups_unlock_next_weeks_even_with_feed_aliases() {
        let data = json!({"duviriCycle":{"choices":[
            {"category":"normal","choices":["Garuda","Hildryn","Baruuk"]},
            {"categoryKey":"EXC_HARD","choices":["Atomos","Miter","DualToxocyst","Torid","DualIchor"]}
        ]}});
        let result = plan(&data);
        assert_eq!(
            result["normal"]["weeks"][1],
            json!(["Excalibur", "Trinity", "Ember"])
        );
        assert_eq!(result["steel"]["current"][1], "Dual Toxocyst");
        assert_eq!(result["steel"]["weeks"][1][0], "Ack & Brunt");
        let partial = forecast(&CIRCUIT_ROTATION, &["Torid", "Atomos", "Miter"]);
        assert_eq!(partial["current"], json!(["Torid", "Atomos", "Miter"]));
        assert!(partial["weeks"].as_array().unwrap().is_empty());
    }
}
