use crate::{fetch_bytes, fetch_json};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeSet, time::UNIX_EPOCH};

pub(crate) fn public_schedule() -> Result<(Vec<Entry>, Option<&'static str>), String> {
    let raw = fetch_bytes("https://browse.wf/arbys.txt", 2 * 1024 * 1024)?;
    let raw = std::str::from_utf8(&raw).map_err(|error| error.to_string())?;
    let (nodes, warning) = match fetch_json(
        "https://raw.githubusercontent.com/WFCD/warframe-worldstate-data/master/data/solNodes.json",
    ) {
        Ok(nodes) => (nodes, None),
        Err(_) => (
            Value::Null,
            Some("Les noms de nœuds sont indisponibles. Leurs identifiants restent affichés."),
        ),
    };
    let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
    Ok((schedule(raw, &nodes, now)?, warning))
}

const HOUR: i64 = 3_600_000;
const HORIZON: i64 = 60 * 24 * HOUR;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    pub(crate) epoch_ms: i64,
    pub(crate) node_id: String,
    pub(crate) node: String,
    pub(crate) mission: Option<String>,
    pub(crate) faction: Option<String>,
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// Read browse.wf's hourly schedule and enrich IDs with the WFCD node catalog.
pub(super) fn schedule(raw: &str, nodes: &Value, now: i64) -> Result<Vec<Entry>, String> {
    let earliest = now.saturating_sub(HOUR);
    let latest = now.saturating_add(HORIZON);
    let keys: BTreeSet<_> = raw
        .lines()
        .filter_map(|line| {
            let (epoch, id) = line.trim().split_once(',')?;
            let epoch = epoch.trim().parse::<i64>().ok()?.checked_mul(1000)?;
            let id = id.trim();
            if epoch <= earliest || epoch > latest || !(2..=120).contains(&id.len()) {
                return None;
            }
            id.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_./:-".contains(&byte))
                .then_some((epoch, id))
        })
        .collect();
    if keys.is_empty() {
        return Err("Aucun créneau d’arbitrage disponible dans les 60 prochains jours.".into());
    }
    Ok(keys
        .into_iter()
        .map(|(epoch_ms, id)| {
            let info = &nodes[id];
            Entry {
                epoch_ms,
                node_id: id.into(),
                node: text(&info["value"]).unwrap_or_else(|| id.into()),
                mission: text(&info["type"]),
                faction: text(&info["enemy"]),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn schedule_keeps_active_hour_sorts_and_preserves_unknown_nodes() {
        let now = 12 * HOUR;
        let raw = "46800,SolNode2\n43200,SolNode1\n39600,SolNode0\n43200,SolNode1\n1,Old\n46800,unexpected,text\n";
        let nodes =
            json!({"SolNode1":{"value":"Hydron (Sedna)","type":"Defense","enemy":"Grineer"}});
        let result = schedule(raw, &nodes, now).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].epoch_ms, now);
        assert_eq!(result[0].node, "Hydron (Sedna)");
        assert_eq!(result[0].faction.as_deref(), Some("Grineer"));
        assert_eq!(result[1].node, "SolNode2");
        assert_eq!(result[1].mission, None);
        assert!(schedule("1,Old", &nodes, now).is_err());
    }
}
