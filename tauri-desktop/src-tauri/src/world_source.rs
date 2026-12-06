use serde_json::{json, Value};
use std::sync::OnceLock;
use wfhelper_rust::world;

const OFFICIAL: &str = "https://api.warframe.com/cdn/worldState.php";
const NODES: &str =
    "https://raw.githubusercontent.com/WFCD/warframe-worldstate-data/master/data/solNodes.json";
const MAX_SOURCE_AGE_MS: i64 = 15 * 60_000;
// WFHelper 2.1.1 config/runtime/worldState.ts clock constants.
const VALLIS_EPOCH_MS: i64 = 1_541_837_628_000; // 2018-11-10T08:13:48Z
const VALLIS_PERIOD_MS: i64 = 1_600_000;
const VALLIS_WARM_MS: i64 = 400_000;
const CETUS_NIGHT_MS: i64 = 3_000_000;
const BOUNTY_PERIOD_MS: i64 = 9_000_000;
const DUVIRI_MOOD_MS: i64 = 7_200_000;
const DUVIRI_MOODS: [&str; 5] = ["sorrow", "fear", "joy", "anger", "envy"];

pub(super) struct Snapshot {
    pub(super) payload: Value,
    pub(super) state: world::WorldState,
    pub(super) partial: bool,
    pub(super) warning: Option<String>,
}

pub(super) fn fetch(now: i64) -> Result<Snapshot, String> {
    static NODE_NAMES: OnceLock<Value> = OnceLock::new();
    load(now, |url| {
        if url != NODES {
            return crate::fetch_json(url);
        }
        if let Some(nodes) = NODE_NAMES.get() {
            return Ok(nodes.clone());
        }
        let nodes = crate::fetch_json(url)?;
        if nodes.is_object() {
            let _ = NODE_NAMES.set(nodes.clone());
        }
        Ok(nodes)
    })
}

fn load(
    now: i64,
    mut get: impl FnMut(&'static str) -> Result<Value, String>,
) -> Result<Snapshot, String> {
    let primary_error = match get(world::PC_ENDPOINT).and_then(|payload| {
        let state = world::parse(&payload, now).map_err(|error| error.to_string())?;
        if state
            .source_timestamp_ms
            .is_some_and(|time| !fresh(time, now))
        {
            return Err("Horodatage périmé ou futur.".into());
        }
        Ok(Snapshot {
            payload,
            state,
            partial: false,
            warning: None,
        })
    }) {
        Ok(snapshot) => return Ok(snapshot),
        Err(error) => error,
    };
    let mut normalize = || -> Result<Snapshot, String> {
        let raw = get(OFFICIAL)?;
        let source = raw["Time"]
            .as_i64()
            .and_then(|seconds| seconds.checked_mul(1000))
            .filter(|&time| fresh(time, now))
            .ok_or("Horodatage officiel absent, périmé ou futur.")?;
        let mut payload = project(&raw, source, now)?;
        if let Ok(nodes) = get(NODES) {
            enrich_nodes(&mut payload, &nodes);
        }
        let state = world::parse(&payload, now).map_err(|error| error.to_string())?;
        let warning =
            format!("WFCD indisponible · {primary_error} Données partielles de Digital Extremes.");
        Ok(Snapshot {
            payload,
            state,
            partial: true,
            warning: Some(warning),
        })
    };
    normalize().map_err(|error| format!("WFCD · {primary_error} Digital Extremes · {error}"))
}

fn fresh(time: i64, now: i64) -> bool {
    time > 0 && (-120_000..=MAX_SOURCE_AGE_MS).contains(&now.saturating_sub(time))
}

fn date(value: &Value) -> Option<i64> {
    let value = &value["$date"];
    let time = value
        .as_i64()
        .or_else(|| value["$numberLong"].as_str()?.parse().ok())?;
    (1..=253_402_300_799_999).contains(&time).then_some(time)
}

fn dates(entry: &Value) -> Option<(i64, i64)> {
    let start = date(&entry["Activation"])?;
    let end = date(&entry["Expiry"])?;
    (start < end).then_some((start, end))
}

fn mission_type(raw: &str) -> &str {
    match raw {
        "MT_ALCHEMY" => "Alchemy",
        "MT_ARMAGEDDON" => "Void Armageddon",
        "MT_ARTIFACT" => "Disruption",
        "MT_ASSASSINATION" => "Assassination",
        "MT_ASSAULT" => "Assault",
        "MT_CAPTURE" => "Capture",
        "MT_CORRUPTION" => "Void Flood",
        "MT_DEFENSE" => "Defense",
        "MT_EVACUATION" => "Defection",
        "MT_EXCAVATE" => "Excavation",
        "MT_EXTERMINATION" => "Exterminate",
        "MT_HIVE" => "Hive",
        "MT_INTEL" => "Spy",
        "MT_MOBILE_DEFENSE" => "Mobile Defense",
        "MT_PURIFY" => "Infested Salvage",
        "MT_RESCUE" => "Rescue",
        "MT_RETRIEVAL" => "Hijack",
        "MT_SABOTAGE" => "Sabotage",
        "MT_SURVIVAL" => "Survival",
        "MT_TERRITORY" => "Interception",
        "MT_VOID_CASCADE" => "Void Cascade",
        value => value,
    }
}

fn fissure(entry: &Value, storm: bool) -> Option<Value> {
    let modifier = entry[if storm {
        "ActiveMissionTier"
    } else {
        "Modifier"
    }]
    .as_str()?;
    let (tier, steel) = modifier
        .strip_suffix("Hard")
        .map_or((modifier, false), |tier| (tier, true));
    let tier = match tier {
        "VoidT1" => "Lith",
        "VoidT2" => "Meso",
        "VoidT3" => "Neo",
        "VoidT4" => "Axi",
        "VoidT5" => "Requiem",
        "VoidT6" => "Omnia",
        _ => return None,
    };
    let (activation, expiry) = dates(entry)?;
    let id = entry["_id"]["$oid"]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 120)?;
    let node = entry["Node"]
        .as_str()
        .filter(|node| !node.is_empty() && node.len() <= 120)?;
    let mission = if storm {
        "Railjack"
    } else {
        mission_type(entry["MissionType"].as_str()?)
    };
    Some(json!({
        "id": id, "activation": activation, "expiry": expiry, "tier": tier, "node": node,
        "missionType": mission, "isHard": steel || entry["Hard"] == true, "isStorm": storm
    }))
}

fn enrich_nodes(payload: &mut Value, nodes: &Value) {
    if let Some(fissures) = payload["fissures"].as_array_mut() {
        for fissure in fissures {
            let Some(node) = fissure["node"].as_str() else {
                continue;
            };
            let entry = &nodes[node];
            if let Some(name) = entry["value"]
                .as_str()
                .filter(|name| !name.trim().is_empty())
            {
                fissure["node"] = json!(name);
            }
            if fissure["isStorm"] == true {
                if let Some(mission) = entry["type"]
                    .as_str()
                    .filter(|name| !name.trim().is_empty())
                {
                    fissure["missionType"] = json!(mission);
                }
            }
        }
    }
}

fn vendor(entries: &Value, character: &str) -> Option<Value> {
    let entry = if let Some(entries) = entries.as_array() {
        entries.first()?
    } else {
        entries
    };
    let (activation, expiry) = dates(entry)?;
    let relay = entry["Node"].as_str()?.trim();
    if relay.is_empty() {
        return None;
    }
    let location = match relay {
        "MercuryHUB" => "Larunda Relay (Mercury)",
        "SaturnHUB" => "Kronia Relay (Saturn)",
        "MarsHUB" => "Strata Relay (Mars)",
        "CerberusHUB" | "PlutoHUB" => "Orcus Relay (Pluto)",
        "EarthHUB" => "Larunda Relay (Earth)",
        "VenusHUB" => "Vesper Relay (Venus)",
        "EuropaHUB" => "Leonov Relay (Europa)",
        "NeptuneHUB" | "TradeHUB1" => "Maroo’s Bazaar (Mars)",
        _ => relay,
    };
    let inventory: Vec<_> = super::rows(&entry["Manifest"])
        .take(500)
        .filter_map(|row| {
            let item = row["ItemType"].as_str()?;
            if !item.starts_with("/Lotus/") || item.contains("BaroTreasureBox") {
                return None;
            }
            let id = item.replacen("/Lotus/StoreItems/", "/Lotus/", 1);
            let item = crate::item_catalog::presentation(&id).name;
            Some(
                json!({"uniqueName":id, "item":item, "ducats":row["PrimePrice"].as_u64(),
            "credits":row["RegularPrice"].as_u64()}),
            )
        })
        .collect();
    Some(
        json!({"activation":activation, "expiry":expiry, "character":character,
        "location":location, "inventory":inventory}),
    )
}

fn bounty_cycle(raw: &Value, tag: &str, now: i64, long: &str, short: &str) -> Option<Value> {
    let mut windows = super::rows(&raw["SyndicateMissions"])
        .filter(|entry| entry["Tag"] == tag)
        .filter_map(dates)
        .filter(|&(start, end)| {
            start <= now
                && now < end
                && (CETUS_NIGHT_MS..=BOUNTY_PERIOD_MS + 5_000).contains(&(end - start))
        });
    let (start, end) = windows.next()?;
    if windows.any(|window| window != (start, end)) {
        return None;
    }
    let short_start = end - CETUS_NIGHT_MS;
    let (phase, start, end) = if now < short_start {
        (long, start, short_start)
    } else {
        (short, short_start, end)
    };
    Some(json!({"state":phase,"activation":start,"expiry":end}))
}

fn vallis_cycle(now: i64) -> Value {
    let elapsed = (now - VALLIS_EPOCH_MS).rem_euclid(VALLIS_PERIOD_MS);
    let period_start = now - elapsed;
    let (phase, start, end) = if elapsed < VALLIS_WARM_MS {
        ("warm", period_start, period_start + VALLIS_WARM_MS)
    } else {
        (
            "cold",
            period_start + VALLIS_WARM_MS,
            period_start + VALLIS_PERIOD_MS,
        )
    };
    json!({"state":phase,"activation":start,"expiry":end})
}

fn duviri_cycle(now: i64) -> Value {
    let period = now.div_euclid(DUVIRI_MOOD_MS);
    let mood = period.rem_euclid(DUVIRI_MOODS.len() as i64) as usize;
    let start = period * DUVIRI_MOOD_MS;
    json!({
        "state": DUVIRI_MOODS[mood],
        "nextState": DUVIRI_MOODS[(mood + 1) % DUVIRI_MOODS.len()],
        "activation": start, "expiry": start + DUVIRI_MOOD_MS,
    })
}

fn project(raw: &Value, source: i64, now: i64) -> Result<Value, String> {
    let mut fissures = Vec::new();
    for (field, storm) in [("ActiveMissions", false), ("VoidStorms", true)] {
        let entries = match raw.get(field) {
            Some(value) => value
                .as_array()
                .filter(|entries| entries.len() <= 512)
                .ok_or("Liste officielle des fissures invalide.")?,
            None if storm => continue,
            None => return Err("Liste officielle des fissures absente.".into()),
        };
        let mapped: Vec<_> = entries
            .iter()
            .filter_map(|entry| fissure(entry, storm))
            .collect();
        if !entries.is_empty() && mapped.is_empty() {
            return Err("Aucune fissure officielle reconnue dans la liste reçue.".into());
        }
        fissures.extend(mapped);
    }
    let season = &raw["SeasonInfo"];
    let nightwave = dates(season).map(|(activation, expiry)| {
        json!({
            "season": season["Season"].as_u64(), "tag": season["AffiliationTag"].as_str(),
            "activation": activation, "expiry": expiry,
        })
    });
    Ok(json!({
        "timestamp": source, "fissures": fissures,
        "voidTrader":vendor(&raw["VoidTraders"], "Baro Ki’Teer"),
        "vaultTrader":vendor(&raw["PrimeVaultTraders"], "Varzia"),
        "nightwave":nightwave,
        "cetusCycle": bounty_cycle(raw, "CetusSyndicate", now, "day", "night"),
        "cambionCycle": bounty_cycle(raw, "EntratiSyndicate", now, "fass", "vome"),
        "vallisCycle": vallis_cycle(now),
        "duviriCycle": duviri_cycle(now),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn date(ms: i64) -> Value {
        json!({"$date":{"$numberLong":ms.to_string()}})
    }

    #[test]
    fn cycles_keep_exact_phase_and_expiry_when_node_metadata_is_unavailable() {
        let now = 1_796_575_580_000_i64;
        let raw = json!({"Time": now / 1000, "ActiveMissions": [], "SyndicateMissions": [
            {"Tag":"CetusSyndicate","Activation":date(now-1000),"Expiry":date(now+3_000_001)},
            {"Tag":"EntratiSyndicate","Activation":date(now-1000),"Expiry":date(now+3_000_000)}
        ]});
        let fetch = |url| match url {
            OFFICIAL => Ok(raw.clone()),
            _ => Err("offline".into()),
        };
        let snapshot = load(now, fetch).unwrap();
        assert!(snapshot.partial);
        assert_eq!(snapshot.state.cycles.len(), 4);
        assert_eq!(snapshot.payload["cetusCycle"]["state"], "day");
        assert_eq!(snapshot.payload["cetusCycle"]["expiry"], now + 1);
        assert_eq!(snapshot.payload["cambionCycle"]["state"], "vome");
        assert_eq!(snapshot.payload["cambionCycle"]["expiry"], now + 3_000_000);
        assert_eq!(snapshot.payload["vallisCycle"]["state"], "warm");
        assert_eq!(snapshot.payload["duviriCycle"]["state"], "envy");
        assert_eq!(snapshot.payload["duviriCycle"]["nextState"], "sorrow");
        assert!(snapshot.payload.get("earthCycle").is_none());
        assert_eq!(
            load(now + 1, fetch).unwrap().payload["cetusCycle"]["state"],
            "night"
        );
        let expired = load(now + 3_000_000, |url| match url {
            OFFICIAL => {
                let mut later = raw.clone();
                later["Time"] = json!((now + 3_000_000) / 1000);
                Ok(later)
            }
            _ => Err("offline".into()),
        })
        .unwrap();
        assert!(expired.payload["cambionCycle"].is_null());
        assert_eq!(expired.payload["cetusCycle"]["state"], "night");
    }

    #[test]
    fn fixed_clocks_advance_only_at_the_published_boundary() {
        let raw = json!({"ActiveMissions":[]});
        let epoch = 1_541_837_628_000_i64;
        for (now, phase) in [
            (epoch, "warm"),
            (epoch + 399_999, "warm"),
            (epoch + 400_000, "cold"),
            (epoch + 1_599_999, "cold"),
            (epoch + 1_600_000, "warm"),
        ] {
            assert_eq!(
                load(now, |url| match url {
                    OFFICIAL => {
                        let mut data = raw.clone();
                        data["Time"] = json!(now / 1000);
                        Ok(data)
                    }
                    _ => Err("offline".into()),
                })
                .unwrap()
                .payload["vallisCycle"]["state"],
                phase
            );
        }
    }

    #[test]
    fn falls_through_to_fresh_official_fissures_and_vendor_windows() {
        let now = 1_796_575_580_000_i64;
        let raw = json!({
            "Time": now / 1000,
            "ActiveMissions": [
                {"_id":{"$oid":"normal"},"Node":"SolNode166","MissionType":"MT_SURVIVAL",
                    "Modifier":"VoidT4","Activation":date(now-1000),"Expiry":date(now+1000)},
                {"_id":{"$oid":"expired"},"Node":"SolNode166","MissionType":"MT_SURVIVAL",
                    "Modifier":"VoidT4","Activation":date(now-2000),"Expiry":date(now)}
            ],
            "VoidStorms": [
                {"_id":{"$oid":"storm"},"Node":"CrewBattleNode535","ActiveMissionTier":"VoidT2Hard",
                    "Activation":date(now-500),"Expiry":date(now+3000)}
            ],
            "VoidTraders":[{"Node":"MercuryHUB","Activation":date(now+1000),"Expiry":date(now+2000),
                "Manifest":[{"ItemType":"/Lotus/StoreItems/Upgrades/Mods/FusionBundles/FusionBundleRare","PrimePrice":300,"RegularPrice":150000}]}],
            "PrimeVaultTraders":[{"Node":"TradeHUB1","Activation":date(now-1000),"Expiry":date(now+2000),
                "Manifest":[{"ItemType":"/Lotus/Types/StoreItems/Packages/MegaPrimeVault/MPVSevagothPrimeSinglePack","PrimePrice":6}]}],
            "SeasonInfo":{"Season":18,"AffiliationTag":"RadioLegionIntermission16Syndicate",
                "Activation":date(now-1000),"Expiry":date(now+1000)}
        });
        let mut calls = Vec::new();
        let snapshot = load(now, |url| {
            calls.push(url);
            match url {
                world::PC_ENDPOINT => Err("offline".into()),
                OFFICIAL => Ok(raw.clone()),
                NODES => Ok(json!({"SolNode166":{"value":"Mot (Void)"},"CrewBattleNode535":{"type":"Skirmish"}})),
                _ => unreachable!(),
            }
        }).unwrap();
        assert_eq!(calls, [world::PC_ENDPOINT, OFFICIAL, NODES]);
        assert!(snapshot.partial);
        assert!(snapshot.warning.unwrap().contains("offline"));
        assert_eq!(snapshot.state.source_timestamp_ms, Some(now));
        assert_eq!(snapshot.state.fissures.len(), 2);
        assert_eq!(snapshot.state.fissures[0].node, "Mot (Void)");
        assert_eq!(
            snapshot.state.fissures[1].mode,
            world::FissureMode::SteelPathStorm
        );
        assert_eq!(snapshot.state.fissures[1].mission, "Skirmish");
        assert_eq!(
            snapshot.state.baro.unwrap().status,
            world::BaroStatus::Upcoming
        );
        assert_eq!(
            snapshot.payload["voidTrader"]["inventory"][0]["uniqueName"],
            "/Lotus/Upgrades/Mods/FusionBundles/FusionBundleRare"
        );
        assert_eq!(
            snapshot.payload["vaultTrader"]["inventory"][0]["uniqueName"],
            "/Lotus/Types/StoreItems/Packages/MegaPrimeVault/MPVSevagothPrimeSinglePack"
        );
        let stock = super::super::baro::stock(None);
        let vendors = super::super::vendors::snapshot(&snapshot.payload, now, &stock);
        assert_eq!(vendors["varzia"]["packs"].as_array().unwrap().len(), 1);
        assert_eq!(vendors["varzia"]["location"], "Maroo’s Bazaar (Mars)");
        assert_eq!(
            snapshot.payload["nightwave"]["tag"],
            "RadioLegionIntermission16Syndicate"
        );
        assert!(snapshot.payload.get("earthCycle").is_none());
    }

    #[test]
    fn keeps_primary_when_valid_and_never_promotes_stale_or_malformed_fallback() {
        let now = 1_796_575_580_000_i64;
        let primary = load(now, |url| {
            assert_eq!(url, world::PC_ENDPOINT);
            Ok(json!({"fissures":[]}))
        })
        .unwrap();
        assert!(!primary.partial);
        for invalid in [
            json!({"Time": now / 1000 - 901,"ActiveMissions":[]}),
            json!({"Time": now / 1000,"ActiveMissions":[{"junk":true}]}),
            json!({"Time": now / 1000,"ActiveMissions":[],"VoidStorms":true}),
        ] {
            let error = load(now, |url| match url {
                world::PC_ENDPOINT => Ok(json!({"message":"status page"})),
                OFFICIAL => Ok(invalid.clone()),
                _ => unreachable!(),
            })
            .err()
            .unwrap();
            assert!(error.contains("WFCD"));
            assert!(error.contains("Digital Extremes"));
        }
    }
}
