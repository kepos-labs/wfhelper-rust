use serde_json::{json, Value};
use std::collections::BTreeSet;

const METRICS: [&str; 4] = ["shieldSec", "legSec", "bodySec", "pylonSec"];
const LEGS: [&str; 4] = ["frontLeft", "frontRight", "backLeft", "backRight"];
const EPSILON: f64 = 0.02;

fn seconds(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|value| (0.0..=604_800.0).contains(value))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= EPSILON
}

struct Phase {
    index: u64,
    total: f64,
    parts: [f64; 4],
    shields: Vec<(String, f64)>,
    legs: Vec<(String, f64)>,
}

impl Phase {
    fn parse(row: &Value) -> Option<Self> {
        let index = row["index"]
            .as_u64()
            .filter(|value| (1..=4).contains(value))?;
        let total = seconds(&row["totalSec"])?;
        let parts = METRICS.map(|key| seconds(&row[key]));
        let [Some(shield), Some(leg), Some(body), Some(pylon)] = parts else {
            return None;
        };
        let bounded_entries = |key| row[key].as_array().filter(|rows| rows.len() <= 128);
        let shields = bounded_entries("shields")?
            .iter()
            .map(|row| {
                let element = row["element"].as_str().filter(|text| {
                    !text.is_empty()
                        && text.len() <= 40
                        && text
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"_ -".contains(&byte))
                })?;
                Some((element.to_owned(), seconds(&row["seconds"])?))
            })
            .collect::<Option<Vec<_>>>()?;
        let legs = bounded_entries("legs")?
            .iter()
            .map(|row| {
                let leg = row["leg"].as_str().filter(|leg| LEGS.contains(leg))?;
                Some((leg.to_owned(), seconds(&row["seconds"])?))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            index,
            total,
            parts: [shield, leg, body, pylon],
            shields,
            legs,
        })
    }

    fn consistent(&self) -> bool {
        let legs = self
            .legs
            .iter()
            .map(|(leg, _)| leg)
            .collect::<BTreeSet<_>>();
        self.legs.len() == 4
            && legs.len() == 4
            && (self.index == 2 || !self.shields.is_empty())
            && self.parts.iter().sum::<f64>() <= self.total + EPSILON
            && close(
                self.parts[0],
                self.shields.iter().map(|(_, time)| time).sum(),
            )
            && close(self.parts[1], self.legs.iter().map(|(_, time)| time).sum())
    }

    fn view(&self) -> Value {
        let [shield, leg, body, pylon] = self.parts;
        json!({
            "index":self.index, "total":self.total, "shield":shield, "leg":leg, "body":body, "pylon":pylon,
            "shields":self.shields, "legs":self.legs,
        })
    }
}

pub(super) fn profit_taker(row: &Value, duration: f64, started: u64) -> Value {
    let flight = seconds(&row["flightSec"]);
    let totals = METRICS.map(|key| seconds(&row[key]));
    let phases: Vec<_> = (1..=4)
        .filter_map(|index| {
            let mut matches = row["phases"]
                .as_array()?
                .iter()
                .filter(|phase| phase["index"] == index);
            let phase = Phase::parse(matches.next()?)?;
            matches.next().is_none().then_some(phase)
        })
        .collect();
    let explicit = [
        ("aborted", "Abandonnée"),
        ("bugged", "Incident signalé"),
        ("hostMigration", "Migration d’hôte"),
        ("flightUnreliable", "Trajet estimé"),
    ]
    .into_iter()
    .find_map(|(key, label)| (row[key].as_bool() == Some(true)).then_some(label));
    let consistent = flight.is_some_and(|flight| {
        close(
            duration,
            flight + phases.iter().map(|phase| phase.total).sum::<f64>(),
        )
    }) && row["endedAt"]
        .as_u64()
        .is_some_and(|end| (started..253_402_300_800_000).contains(&end))
        && row["phases"].as_array().is_some_and(|raw| raw.len() == 4)
        && phases.len() == 4
        && phases.iter().all(Phase::consistent)
        && totals.iter().enumerate().all(|(index, total)| {
            total.is_some_and(|value| {
                close(value, phases.iter().map(|phase| phase.parts[index]).sum())
            })
        });
    let exclusion = row["duplicateOf"]
        .is_string()
        .then_some("Doublon")
        .or(explicit)
        .or_else(|| {
            if row["complete"].as_bool() != Some(true) {
                Some("Incomplète")
            } else if duration <= 0.0 || !consistent {
                Some("Chronométrage incomplet ou incohérent")
            } else {
                None
            }
        });
    let [shield, leg, body, pylon] = totals;
    json!({
        "exclusion":exclusion, "flight":flight,
        "flight_unreliable": row["flightUnreliable"].as_bool() == Some(true), "shield":shield, "leg":leg, "body":body, "pylon":pylon,
        "phases":phases.iter().map(Phase::view).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_consistent_profit_taker_times_enter_statistics() {
        let phases: Vec<_> = (1..=4).map(|index| {
            let (shield, shields) = if index == 2 { (0, json!([])) } else { (1, json!([{"element":"heat","seconds":1}])) };
            json!({"index":index, "totalSec":10, "shieldSec":shield, "legSec":4, "bodySec":2, "pylonSec":1,
                "shields":shields, "legs":LEGS.map(|leg| json!({"leg":leg, "seconds":1}))})
        }).collect();
        let mut row = json!({"complete":true, "flightSec":10, "shieldSec":3, "legSec":16, "bodySec":8,
            "pylonSec":4, "phases":phases, "endedAt":1500000005000_u64});
        let start = 1_500_000_000_000;
        let good = profit_taker(&row, 50.0, start);
        assert!(good["exclusion"].is_null());
        assert_eq!(good["phases"][1]["shield"], 0.0);
        assert!(profit_taker(&row, 51.0, start)["exclusion"].is_string());
        row["phases"][0]["legs"][0]["leg"] = json!("invalid");
        let failed = profit_taker(&row, 50.0, start);
        assert!(failed["exclusion"].is_string());
        assert_eq!(failed["phases"].as_array().unwrap().len(), 3);
    }
}
