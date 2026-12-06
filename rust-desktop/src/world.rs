use serde_json::Value;
use std::{collections::BTreeSet, fmt};

pub const PC_ENDPOINT: &str = "https://api.warframestat.us/pc";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FissureMode {
    Normal,
    SteelPath,
    VoidStorm,
    SteelPathStorm,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Fissure {
    pub id: String,
    pub node: String,
    pub mission: String,
    pub enemy: Option<String>,
    pub tier: String,
    pub start_ms: Option<i64>,
    pub end_ms: i64,
    pub mode: FissureMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleKind {
    Earth,
    Cetus,
    OrbVallis,
    Cambion,
    Duviri,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Cycle {
    pub kind: CycleKind,
    pub state: String,
    pub start_ms: Option<i64>,
    pub end_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaroStatus {
    Upcoming,
    Active,
    Ended,
}

#[derive(Debug, PartialEq, Eq)]
pub struct BaroOffer {
    pub item: String,
    pub ducats: Option<u64>,
    pub credits: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Baro {
    pub character: String,
    pub location: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub status: BaroStatus,
    pub inventory: Vec<BaroOffer>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct WorldState {
    pub source_timestamp_ms: Option<i64>,
    pub fissures: Vec<Fissure>,
    pub cycles: Vec<Cycle>,
    pub baro: Option<Baro>,
    pub circuit_hard_choices: Vec<String>,
    pub dropped_entries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldError {
    UnrecognizedPayload,
}

impl fmt::Display for WorldError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Réponse d’état du monde non reconnue")
    }
}

impl std::error::Error for WorldError {}

const CYCLES: [(&str, CycleKind); 5] = [
    ("earthCycle", CycleKind::Earth),
    ("cetusCycle", CycleKind::Cetus),
    ("vallisCycle", CycleKind::OrbVallis),
    ("cambionCycle", CycleKind::Cambion),
    ("duviriCycle", CycleKind::Duviri),
];

fn text(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn digits(bytes: &[u8]) -> Option<i64> {
    (!bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit)).then(|| {
        bytes
            .iter()
            .fold(0, |value, byte| value * 10 + i64::from(byte - b'0'))
    })
}

fn timestamp(value: &Value) -> Option<i64> {
    time_value(value)
}

/// Read a WFCD UTC string or milliseconds from the normalized official fallback.
pub fn time_value(value: &Value) -> Option<i64> {
    match value.as_str() {
        Some(text) => parse_time(text),
        None => value.as_i64().filter(|time| (1..=253_402_300_799_999).contains(time)),
    }
}

pub fn parse_time(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let year = digits(&bytes[..4])?;
    let month = digits(&bytes[5..7])?;
    let day = digits(&bytes[8..10])?;
    let hour = digits(&bytes[11..13])?;
    let minute = digits(&bytes[14..16])?;
    let second = digits(&bytes[17..19])?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        28 + i64::from(leap),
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
    if !(1..=12).contains(&month)
        || !(1..=days[month as usize - 1]).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }

    let rest = &bytes[19..];
    let (millis, zone) = if let Some(fraction) = rest.strip_prefix(b".") {
        let digits_len = fraction
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        let precision = digits_len.min(3);
        let millis = digits(&fraction[..precision])? * 10_i64.pow(3 - precision as u32);
        (millis, &fraction[digits_len..])
    } else {
        (0, rest)
    };
    let offset = match zone {
        [b'Z' | b'z'] => 0,
        [sign @ (b'+' | b'-'), first, second, b':', third, fourth] => {
            let h = digits(&[*first, *second])?;
            let m = digits(&[*third, *fourth])?;
            if h > 23 || m > 59 {
                return None;
            }
            (h * 60 + m) * if *sign == b'+' { 1 } else { -1 }
        }
        _ => return None,
    };

    // Count complete Gregorian years plus elapsed days within the year.
    let preceding_year = year - 1;
    let days_before_year = 365 * preceding_year + preceding_year.div_euclid(4)
        - preceding_year.div_euclid(100)
        + preceding_year.div_euclid(400);
    let days_since_epoch =
        days_before_year + days[..month as usize - 1].iter().sum::<i64>() + day - 1 - 719_162;
    Some((((days_since_epoch * 24 + hour) * 60 + minute - offset) * 60 + second) * 1000 + millis)
}

fn bounds(value: &Value) -> Option<(Option<i64>, i64)> {
    let start_ms = match value.get("activation").filter(|value| !value.is_null()) {
        Some(activation) => Some(timestamp(activation)?),
        None => None,
    };
    let end_ms = timestamp(&value["expiry"])?;
    if start_ms.is_some_and(|start| start >= end_ms) {
        return None;
    }
    Some((start_ms, end_ms))
}

fn active(start: Option<i64>, end: i64, now: i64) -> bool {
    start.is_none_or(|start| start <= now) && now < end
}

fn fissure(value: &Value) -> Option<Fissure> {
    let (start_ms, end_ms) = bounds(value)?;
    let mode = match (value["isHard"].as_bool(), value["isStorm"].as_bool()) {
        (Some(true), Some(true)) => FissureMode::SteelPathStorm,
        (_, Some(true)) => FissureMode::VoidStorm,
        (Some(true), _) => FissureMode::SteelPath,
        _ => FissureMode::Normal,
    };
    Some(Fissure {
        id: text(&value["id"])?.into(),
        node: text(&value["node"])?.into(),
        mission: text(&value["missionType"])
            .or_else(|| text(&value["mission"]))?
            .into(),
        enemy: text(&value["enemy"]).map(str::to_owned),
        tier: text(&value["tier"])?.into(),
        start_ms,
        end_ms,
        mode,
    })
}

fn cycle(value: &Value, kind: CycleKind) -> Option<Cycle> {
    let (start_ms, end_ms) = bounds(value)?;
    let state = text(&value["state"]).or_else(|| match kind {
        CycleKind::Earth | CycleKind::Cetus => {
            value["isDay"]
                .as_bool()
                .map(|day| if day { "day" } else { "night" })
        }
        CycleKind::OrbVallis => value["isWarm"]
            .as_bool()
            .map(|warm| if warm { "warm" } else { "cold" }),
        CycleKind::Cambion => text(&value["active"]),
        CycleKind::Duviri => None,
    })?;
    Some(Cycle {
        kind,
        state: state.into(),
        start_ms,
        end_ms,
    })
}

fn hard_choices(value: &Value) -> Vec<String> {
    let mut seen = BTreeSet::new();
    value["choices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|group| group["category"] == "hard" || group["categoryKey"] == "EXC_HARD")
        .filter_map(|group| group["choices"].as_array())
        .flatten()
        .filter_map(text)
        .filter(|choice| seen.insert(choice.to_lowercase()))
        .map(str::to_owned)
        .collect()
}

fn baro(value: &Value, now_ms: i64, dropped: &mut usize) -> Option<Baro> {
    let (start_ms, end_ms) = bounds(value)?;
    let start_ms = start_ms?;
    let character = text(&value["character"])?;
    let location = text(&value["location"])?;
    let status = if now_ms < start_ms {
        BaroStatus::Upcoming
    } else if now_ms < end_ms {
        BaroStatus::Active
    } else {
        BaroStatus::Ended
    };
    let mut offers = Vec::new();
    if let Some(inventory) = value.get("inventory") {
        match inventory.as_array() {
            Some(items) => {
                for item in items {
                    if let Some(name) = text(&item["item"]) {
                        offers.push(BaroOffer {
                            item: name.into(),
                            ducats: item["ducats"].as_u64(),
                            credits: item["credits"].as_u64(),
                        });
                    } else {
                        *dropped += 1;
                    }
                }
            }
            None => *dropped += 1,
        }
    }
    Some(Baro {
        character: character.into(),
        location: location.into(),
        start_ms,
        end_ms,
        status,
        inventory: offers,
    })
}

/// Parses the public WFCD PC response documented at https://docs.warframestat.us/.
/// The caller supplies real UTC time. Expired/not-yet-active missions and cycles
/// are omitted. Known empty arrays succeed, while unrelated JSON and responses
/// with no usable section fail so callers can retain the previous snapshot.
pub fn parse(payload: &Value, now_ms: i64) -> Result<WorldState, WorldError> {
    let mut state = WorldState {
        source_timestamp_ms: timestamp(&payload["timestamp"]),
        ..WorldState::default()
    };
    let mut recognized = false;
    if let Some(entries) = payload.get("fissures") {
        if let Some(entries) = entries.as_array() {
            recognized |= entries.is_empty();
            let mut ids = BTreeSet::new();
            for entry in entries {
                match fissure(entry) {
                    Some(row) => {
                        recognized = true;
                        if active(row.start_ms, row.end_ms, now_ms) && ids.insert(row.id.clone()) {
                            state.fissures.push(row);
                        }
                    }
                    None => state.dropped_entries += 1,
                }
            }
        } else {
            state.dropped_entries += 1;
        }
    }
    for (key, kind) in CYCLES {
        if let Some(entry) = payload.get(key).filter(|entry| !entry.is_null()) {
            if let Some(row) = cycle(entry, kind) {
                recognized = true;
                if active(row.start_ms, row.end_ms, now_ms) {
                    if kind == CycleKind::Duviri {
                        state.circuit_hard_choices = hard_choices(entry);
                    }
                    state.cycles.push(row);
                }
            } else {
                state.dropped_entries += 1;
            }
        }
    }
    if let Some(entry) = payload.get("voidTrader").filter(|entry| !entry.is_null()) {
        state.baro = baro(entry, now_ms, &mut state.dropped_entries);
        if state.baro.is_some() {
            recognized = true;
        } else {
            state.dropped_entries += 1;
        }
    }
    if !recognized {
        return Err(WorldError::UnrecognizedPayload);
    }
    state.fissures.sort_by(|first, second| {
        (first.mode, first.end_ms, &first.node, &first.id).cmp(&(
            second.mode,
            second.end_ms,
            &second.node,
            &second.id,
        ))
    });
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_live_fissures_and_preserves_simultaneous_storm_and_steel_path_modes() {
        let payload = json!({"fissures":[
            {"id":"live","node":"Elara","missionType":"Survival","enemy":"Corpus","tier":"Meso",
             "activation":"1970-01-01T00:00:02.591Z","expiry":"1970-01-01T00:00:08.001Z",
             "isStorm":true,"isHard":true},
            {"id":"expired","node":"Elara","missionType":"Survival","tier":"Meso",
             "expiry":"1970-01-01T00:00:05Z"},
            {"id":"future","node":"Elara","missionType":"Survival","tier":"Meso",
             "activation":"1970-01-01T00:00:06Z","expiry":"1970-01-01T00:00:09Z"},
            {"id":"malformed","node":"Elara","missionType":"Survival","tier":"Meso",
             "expiry":"2025-02-29T00:00:09Z"}
        ]});
        let state = parse(&payload, 5_000).unwrap();
        assert_eq!(state.fissures.len(), 1);
        assert_eq!(state.fissures[0].id, "live");
        assert_eq!(state.fissures[0].start_ms, Some(2_591));
        assert_eq!(state.fissures[0].end_ms, 8_001);
        assert_eq!(state.fissures[0].mode, FissureMode::SteelPathStorm);
        assert_eq!(state.dropped_entries, 1);
    }

    #[test]
    fn keeps_current_phase_and_live_hard_choices_without_guessing_an_expired_cycle() {
        let payload = json!({
            "timestamp":"1970-01-01T01:00:02+01:00",
            "earthCycle":{"state":"night","activation":"1970-01-01T00:00:00Z","expiry":"1970-01-01T00:00:04Z"},
            "cetusCycle":{"isDay":true,"expiry":"1970-01-01T00:00:08Z"},
            "duviriCycle":{"state":"joy","expiry":"1970-01-01T00:00:10Z","choices":[
                {"category":"normal","choices":["Excalibur"]},
                {"categoryKey":"EXC_HARD","choices":["Torid","Atomos","Torid"]},
                {"category":"hard","choices":["Miter"]}
            ]}
        });
        let state = parse(&payload, 5_000).unwrap();
        assert_eq!(state.source_timestamp_ms, Some(2_000));
        assert_eq!(state.cycles.len(), 2);
        assert_eq!(state.cycles[0].kind, CycleKind::Cetus);
        assert_eq!(state.cycles[0].state, "day");
        assert_eq!(state.circuit_hard_choices, ["Torid", "Atomos", "Miter"]);
    }

    #[test]
    fn derives_baro_status_from_bounds_and_retains_unknown_prices() {
        let payload = json!({"voidTrader":{
            "character":"Baro Ki'Teer","location":"Larunda Relay","startString":"Now",
            "activation":"1970-01-01T00:00:05Z","expiry":"1970-01-01T00:00:10Z",
            "inventory":[{"item":"Primed Continuity","ducats":350,"credits":110000},
                         {"item":"Decoration","ducats":-1}]
        }});
        let upcoming = parse(&payload, 4_999).unwrap().baro.unwrap();
        assert_eq!(upcoming.status, BaroStatus::Upcoming);
        let active = parse(&payload, 5_000).unwrap().baro.unwrap();
        assert_eq!(active.status, BaroStatus::Active);
        assert_eq!(active.inventory[0].ducats, Some(350));
        assert_eq!(active.inventory[1].ducats, None);
        assert_eq!(
            parse(&payload, 10_000).unwrap().baro.unwrap().status,
            BaroStatus::Ended
        );
    }

    #[test]
    fn distinguishes_empty_fissures_from_an_error_or_unrelated_payload() {
        assert!(parse(&json!({"fissures":[]}), 0)
            .unwrap()
            .fissures
            .is_empty());
        assert!(parse(&json!({"code":502}), 0).is_err());
        assert!(parse(&json!({"fissures":"upstream unavailable"}), 0).is_err());
    }
}
