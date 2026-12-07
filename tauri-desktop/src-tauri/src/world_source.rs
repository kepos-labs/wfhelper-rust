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
        let incomplete = payload["incompleteFissures"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        let mut warning =
            format!("WFCD indisponible · {primary_error} Données partielles de Digital Extremes.");
        if !incomplete.is_empty() {
            warning.push_str(&format!(
                " Données incomplètes pour : {}.",
                incomplete.join(", ")
            ));
        }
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
    if let Some(alerts) = payload["alerts"].as_array_mut() {
        for alert in alerts {
            enrich_activity_node(&mut alert["mission"], nodes);
        }
    }
    if let Some(invasions) = payload["invasions"].as_array_mut() {
        for invasion in invasions {
            enrich_activity_node(invasion, nodes);
        }
    }
    for rotation in ["sortie", "archonHunt"] {
        if let Some(missions) = payload[rotation]["missions"].as_array_mut() {
            for mission in missions {
                enrich_activity_node(mission, nodes);
            }
        }
    }
}

fn enrich_activity_node(activity: &mut Value, nodes: &Value) {
    let node = text_field(&activity["node"]);
    if let Some(name) = node.and_then(|id| text_field(&nodes[id]["value"])) {
        activity["node"] = json!(name);
    }
}

fn text_field(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.len() <= 512)
}

fn activity_reward(reward: &Value) -> Value {
    let item_name = |value: &Value| {
        let path = text_field(value)?;
        let path = path
            .strip_prefix("/Lotus/StoreItems/")
            .map_or_else(|| path.to_owned(), |tail| format!("/Lotus/{tail}"));
        Some(crate::item_catalog::presentation(&path).name.to_string())
    };
    // The existing World consumer prefers countedItems, so merge simple items
    // into the same representation when the raw payload contains both forms.
    let items: Vec<_> = super::rows(&reward["countedItems"])
        .take(200)
        .filter_map(|row| {
            let name = item_name(&row["ItemType"])?;
            let count = row["ItemCount"].as_u64().filter(|count| *count > 0)?;
            Some(json!({"type":name, "count":count}))
        })
        .chain(
            super::rows(&reward["items"])
                .take(200)
                .filter_map(|row| Some(json!({"type":item_name(row)?, "count":1}))),
        )
        .collect();
    json!({"countedItems":items, "credits":reward["credits"].as_u64()})
}

fn alert(entry: &Value, now: i64) -> Option<Value> {
    let (activation, expiry) = dates(entry)?;
    if !(activation <= now && now < expiry) {
        return None;
    }
    let info = &entry["MissionInfo"];
    let node = text_field(&info["location"])?;
    let id = text_field(&entry["_id"]["$oid"])?;
    Some(
        json!({"id":id, "activation":activation, "expiry":expiry, "mission": {
            "node":node, "type":text_field(&info["missionType"]).map(mission_type),
            "minEnemyLevel":info["minEnemyLevel"].as_u64(), "maxEnemyLevel":info["maxEnemyLevel"].as_u64(),
            "reward":activity_reward(&info["missionReward"]),
        }}),
    )
}

fn invasion_faction(raw: &str) -> &str {
    match raw {
        "FC_CORPUS" => "Corpus",
        "FC_GRINEER" => "Grineer",
        "FC_INFESTATION" => "Infested",
        "FC_OROKIN" => "Corrupted",
        "FC_SENTIENT" => "Sentient",
        "FC_NARMER" => "Narmer",
        value => value,
    }
}

fn invasion(entry: &Value, now: i64) -> Option<Value> {
    if entry["Completed"] != false || date(&entry["Activation"])? > now {
        return None;
    }
    if entry
        .get("Expiry")
        .is_some_and(|expiry| date(expiry).is_none_or(|expiry| now >= expiry))
    {
        return None;
    }
    let node = text_field(&entry["Node"])?;
    let attacker = text_field(&entry["Faction"])
        .or_else(|| text_field(&entry["DefenderMissionInfo"]["faction"]))
        .map(invasion_faction);
    let defender = text_field(&entry["DefenderFaction"])
        .or_else(|| text_field(&entry["AttackerMissionInfo"]["faction"]))
        .map(invasion_faction);
    let desc = match entry["LocTag"].as_str() {
        Some("/Lotus/Language/Menu/CorpusInvasionGeneric") => Some("Corpus Siege"),
        Some("/Lotus/Language/Menu/GrineerInvasionGeneric") => Some("Grineer Offensive"),
        Some("/Lotus/Language/Menu/InfestedInvasionGeneric") => Some("Infested Outbreak"),
        _ => None,
    };
    // WFCD's displayed field is signed faction control, not completed-run magnitude.
    let completion = attacker.and_then(|faction| {
        let goal = entry["Goal"].as_i64().filter(|goal| *goal > 0)?;
        let count = entry["Count"].as_i64()?;
        let initial = if faction == "Infested" { 100.0 } else { 50.0 };
        let share = (1.0 + count as f64 / goal as f64) * initial;
        (0.0..=100.0).contains(&share).then_some(share)
    });
    Some(json!({
        "node":node, "desc":desc, "completed":false, "completion":completion,
        "attacker":{"faction":attacker,"factionKey":attacker,"reward":activity_reward(&entry["AttackerReward"])},
        "defender":{"faction":defender,"factionKey":defender,"reward":activity_reward(&entry["DefenderReward"])},
    }))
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

fn darvo_offer(entry: &Value, now: i64) -> Option<Value> {
    let shop_id = text_field(&entry["StoreItem"]).filter(|id| id.starts_with("/Lotus/"))?;
    let expiry = date(&entry["Expiry"]).filter(|&expiry| now < expiry)?;
    let id = super::vendors::canonical_id(shop_id);
    let name = crate::item_catalog::name(&id);
    Some(json!({
        "uniqueName": id, "item": name, "expiry": expiry,
        "discount": entry["Discount"].as_u64(), "originalPrice": entry["OriginalPrice"].as_u64(),
        "salePrice": entry["SalePrice"].as_u64(), "total": entry["AmountTotal"].as_u64(),
        "sold": entry["AmountSold"].as_u64(),
    }))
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

fn circuit_choices(raw: &Value, now: i64) -> Vec<Value> {
    let active = super::rows(&raw["EndlessXpSchedule"])
        .filter(|entry| dates(entry).is_some_and(|(start, end)| (start..end).contains(&now)));
    let mut matched = active.map(|entry| &entry["CategoryChoices"]);
    let Some(choices) = matched.next() else {
        return Vec::new();
    };
    if matched.any(|other| other != choices) {
        return Vec::new();
    }
    [("EXC_NORMAL", "normal", 3), ("EXC_HARD", "hard", 5)]
        .into_iter()
        .filter_map(|(key, name, size)| {
            let mut candidates = super::rows(choices).filter(|entry| entry["Category"] == key);
            let choices = candidates.next()?["Choices"].as_array()?;
            if candidates.any(|entry| entry["Choices"].as_array() != Some(choices))
                || choices.len() != size
            {
                return None;
            }
            let labels: Vec<_> = choices
                .iter()
                .filter_map(text_field)
                .map(split_internal_name)
                .collect();
            let unique: std::collections::BTreeSet<_> = labels
                .iter()
                .map(|name| name.to_ascii_lowercase())
                .collect();
            (unique.len() == size)
                .then_some(json!({"category":name, "categoryKey":key,"choices":labels}))
        })
        .collect()
}

fn split_internal_name(name: &str) -> String {
    let mut result = String::new();
    let mut was_lower_or_digit = false;
    for ch in name.chars() {
        if was_lower_or_digit && ch.is_ascii_uppercase() {
            result.push(' ');
        }
        result.push(ch);
        was_lower_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
    }
    result
}

fn bounty_job(job: &Value, tag: &str, start: i64, end: i64) -> Option<Value> {
    let min = job["minEnemyLevel"].as_u64()?;
    let max = job["maxEnemyLevel"].as_u64()?;
    if min == 0 || min > max {
        return None;
    }
    let deck = text_field(&job["rewards"])
        .filter(|path| path.starts_with("/Lotus/Types/Game/MissionDecks/"));
    let (identity, name) = if let Some(path) =
        text_field(&job["jobType"]).filter(|path| path.starts_with("/Lotus/"))
    {
        let slug = path.rsplit('/').next().filter(|slug| !slug.is_empty())?;
        (path, split_internal_name(slug))
    } else if tag == "EntratiSyndicate" && job["isVault"] == true {
        let chamber = match job["locationTag"].as_str()? {
            "ChamberA" => "A",
            "ChamberB" => "B",
            "ChamberC" => "C",
            _ => return None,
        };
        (chamber, format!("Soute d’isolement · Chambre {chamber}"))
    } else {
        return None;
    };
    let mut detail =
        String::from("Récompenses détaillées indisponibles dans le relevé de secours.");
    if let Some(rank) = job["masteryReq"].as_u64().filter(|rank| *rank > 0) {
        detail.push_str(&format!(" Requiert le rang de maîtrise {rank}."));
    }
    if let Some(labels) = job["xpAmounts"]
        .as_array()
        .filter(|rows| (1..=16).contains(&rows.len()))
        .and_then(|rows| {
            rows.iter()
                .map(|value| value.as_u64().map(|number| number.to_string()))
                .collect::<Option<Vec<_>>>()
        })
    {
        detail.push_str(&format!(" Réputation par étape · {}.", labels.join(" / ")));
    }
    Some(json!({
        "id":format!("{tag}:{identity}:{min}:{max}"),
        "type":name, "activation":start, "expiry":end, "challengeDesc":detail,
        "enemyLevels":[min,max], "uniqueName":deck,
    }))
}

fn bounties(raw: &Value, now: i64) -> Vec<Value> {
    let mut known = std::collections::BTreeMap::<&str, Option<Value>>::new();
    for entry in super::rows(&raw["SyndicateMissions"]).take(128) {
        let Some(tag) = text_field(&entry["Tag"]) else {
            continue;
        };
        let name = match tag {
            "CetusSyndicate" => "Ostrons",
            "SolarisSyndicate" => "Solaris Unis",
            "EntratiSyndicate" => "Entrati",
            _ => continue,
        };
        let Some((start, end)) = dates(entry).filter(|&(start, end)| (start..end).contains(&now))
        else {
            continue;
        };
        let mut unique = std::collections::BTreeSet::new();
        let jobs: Vec<_> = super::rows(&entry["Jobs"])
            .take(64)
            .filter_map(|job| bounty_job(job, tag, start, end))
            .filter(|job| {
                job["id"]
                    .as_str()
                    .is_some_and(|id| unique.insert(id.to_owned()))
            })
            .collect();
        if jobs.is_empty() {
            continue;
        }
        let group = json!({"syndicate":name,"syndicateKey":tag,"activation":start,"expiry":end,"jobs":jobs});
        known
            .entry(tag)
            .and_modify(|previous| {
                if previous.as_ref().is_some_and(|previous| previous != &group) {
                    *previous = None;
                }
            })
            .or_insert(Some(group));
    }
    known.into_values().flatten().collect()
}

fn enum_label(value: &str, prefix: &str) -> String {
    let tail = value.strip_prefix(prefix).unwrap_or(value);
    tail.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let word = word.to_ascii_lowercase();
            let mut chars = word.chars();
            chars
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(chars)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn sortie_modifier(code: &str) -> String {
    let name = match code.strip_prefix("SORTIE_MODIFIER_").unwrap_or(code) {
        "ARMOR" => "Enhanced Enemy Armor",
        "SHIELDS" => "Augmented Enemy Shields",
        "HEALTH" => "Enhanced Enemy Health",
        "EXIMUS" => "Eximus Stronghold",
        "LOW_ENERGY" => "Energy Reduction",
        "LOW_GRAVITY" => "Low Gravity",
        "HIGH_GRAVITY" => "High Gravity",
        "RADIATION" => "Enemy Elemental Enhancement: Radiation",
        "VIRAL" => "Enemy Elemental Enhancement: Viral",
        "CORROSIVE" => "Enemy Elemental Enhancement: Corrosive",
        "MAGNETIC" => "Enemy Elemental Enhancement: Magnetic",
        "GAS" => "Enemy Elemental Enhancement: Gas",
        "EXPLOSION" => "Enemy Elemental Enhancement: Blast",
        "FIRE" => "Enemy Elemental Enhancement: Heat",
        "FREEZE" => "Enemy Elemental Enhancement: Cold",
        "ELECTRICITY" => "Enemy Elemental Enhancement: Electricity",
        "POISON" => "Enemy Elemental Enhancement: Toxin",
        "IMPACT" => "Enemy Physical Enhancement: Impact",
        "PUNCTURE" => "Enemy Physical Enhancement: Puncture",
        "SLASH" => "Enemy Physical Enhancement: Slash",
        "SECONDARY_ONLY" => "Secondary Only",
        "RIFLE_ONLY" => "Assault Rifle Only",
        "SHOTGUN_ONLY" => "Shotgun Only",
        "SNIPER_ONLY" => "Sniper Only",
        "BOW_ONLY" => "Bow Only",
        "MELEE_ONLY" => "Melee Only",
        "HAZARD_RADIATION" => "Radiation Hazard",
        "HAZARD_MAGNETIC" => "Magnetic Anomaly",
        "HAZARD_FIRE" => "Fire Hazard",
        "HAZARD_ICE" | "HAZARD_COLD" => "Cryogenic Leakage",
        "HAZARD_ELECTRICITY" => "Electromagnetic Anomalies",
        "HAZARD_FOG" => "Dense Fog",
        _ => return enum_label(code, "SORTIE_MODIFIER_"),
    };
    name.into()
}

fn sortie(raw: &Value, field: &str, missions: &str, now: i64) -> Option<Value> {
    let entries = &raw[field];
    let entries = entries
        .as_array()
        .map_or_else(|| std::slice::from_ref(entries), Vec::as_slice);
    let mut active = entries.iter().take(64).filter_map(|entry| {
        let (start, end) = dates(entry)?;
        (start..end).contains(&now).then_some((entry, start, end))
    });
    let (entry, start, end) = active.next()?;
    if active.any(|(other, _, _)| other != entry) {
        return None;
    }
    let id = text_field(&entry["_id"]["$oid"])?;
    let boss = text_field(&entry["Boss"]).map(|code| {
        let name = enum_label(code, "SORTIE_BOSS_");
        if field == "LiteSorties" && matches!(name.as_str(), "Amar" | "Boreal" | "Nira") {
            format!("Archon {name}")
        } else {
            name
        }
    });
    let missions: Vec<_> = super::rows(&entry[missions])
        .take(8)
        .filter_map(|mission| {
            Some(json!({
                "node":text_field(&mission["node"])?,
                "missionType":text_field(&mission["missionType"]).map(mission_type),
                "modifier":text_field(&mission["modifierType"]).map(sortie_modifier),
            }))
        })
        .collect();
    Some(json!({"id":id,"activation":start,"expiry":end,"boss":boss,"missions":missions}))
}

fn project(raw: &Value, source: i64, now: i64) -> Result<Value, String> {
    let mut fissures = Vec::new();
    let mut incomplete = Vec::new();
    let mut usable_fissures = false;
    for (field, label, storm) in [
        ("ActiveMissions", "les fissures terrestres", false),
        ("VoidStorms", "les tempêtes du Néant", true),
    ] {
        let entries = match raw.get(field) {
            Some(value) => value.as_array().filter(|entries| entries.len() <= 512),
            None if storm => continue,
            None => None,
        };
        let Some(entries) = entries else {
            incomplete.push(label);
            continue;
        };
        let mapped: Vec<_> = entries
            .iter()
            .filter_map(|entry| fissure(entry, storm))
            .collect();
        usable_fissures |= entries.is_empty() || !mapped.is_empty();
        if mapped.len() < entries.len() {
            incomplete.push(label);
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
    let mut duviri = duviri_cycle(now);
    duviri["choices"] = json!(circuit_choices(raw, now));
    let payload = json!({
        "timestamp": source, "fissures": fissures,
        "incompleteFissures": incomplete,
        "voidTrader":vendor(&raw["VoidTraders"], "Baro Ki’Teer"),
        "vaultTrader":vendor(&raw["PrimeVaultTraders"], "Varzia"),
        "dailyDeals":super::rows(&raw["DailyDeals"]).take(200).filter_map(|entry| darvo_offer(entry, now)).collect::<Vec<_>>(),
        "nightwave":nightwave,
        "sortie":sortie(raw, "Sorties", "Variants", now),
        "archonHunt":sortie(raw, "LiteSorties", "Missions", now),
        "alerts":super::rows(&raw["Alerts"]).take(512).filter_map(|entry| alert(entry, now)).collect::<Vec<_>>(),
        "invasions":super::rows(&raw["Invasions"]).take(512).filter_map(|entry| invasion(entry, now)).collect::<Vec<_>>(),
        "syndicateMissions": bounties(raw, now),
        "cetusCycle": bounty_cycle(raw, "CetusSyndicate", now, "day", "night"),
        "cambionCycle": bounty_cycle(raw, "EntratiSyndicate", now, "fass", "vome"),
        "vallisCycle": vallis_cycle(now),
        "duviriCycle": duviri,
    });
    let usable_activity = ["alerts", "dailyDeals", "invasions", "syndicateMissions"]
        .iter()
        .any(|key| payload[key].as_array().is_some_and(|rows| !rows.is_empty()))
        || payload["duviriCycle"]["choices"]
            .as_array()
            .is_some_and(|choices| !choices.is_empty());
    let usable_window = [
        "voidTrader",
        "vaultTrader",
        "nightwave",
        "sortie",
        "archonHunt",
        "cetusCycle",
        "cambionCycle",
    ]
    .iter()
    .any(|key| payload[key]["expiry"].as_i64().is_some_and(|end| end > now));
    if !usable_fissures && !usable_activity && !usable_window {
        return Err("Aucune section officielle reconnue dans le relevé.".into());
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn date(ms: i64) -> Value {
        json!({"$date":{"$numberLong":ms.to_string()}})
    }

    #[test]
    fn official_darvo_offer_survives_wfcd_failure_and_is_replaced_at_expiry() {
        // Adapted from the raw world-darvo scenario in WFHelper 06fa6897 (e2e/offlineScenario.ts).
        let now = world::parse_time("2026-09-13T12:00:00Z").unwrap();
        let offer_end = now + 86_400_000;
        let offer = |store_item: &str, expiry| {
            json!({"StoreItem":store_item,"Expiry":date(expiry),"Discount":50,
                "OriginalPrice":100,"SalePrice":50,"AmountTotal":1000,"AmountSold":250})
        };
        let braton = offer("/Lotus/StoreItems/Weapons/Tenno/Rifle/Braton", offer_end);
        let trinity = offer("/Lotus/StoreItems/Powersuits/Trinity/Trinity", offer_end + 300_000);
        let stock = super::super::baro::stock(None);
        let fetch = |clock, deals: Vec<Value>| {
            load(clock, |url| match url {
                OFFICIAL => Ok(json!({"Time":clock / 1000,"DailyDeals":deals})),
                _ => Err("fixture unavailable".into()),
            })
        };

        let snapshot = fetch(now, vec![braton.clone()]).unwrap();
        assert!(snapshot.partial);
        assert!(snapshot.warning.unwrap().contains("Données partielles de Digital Extremes"));
        let shown = super::super::activities(&snapshot.payload, now, &stock);
        let deal = &shown["vendors"]["darvo"][0];
        assert_eq!(deal["name"], "Braton");
        // The upstream fixture uses an unindexed shop ID. Keep its display name
        // without guessing an inventory identity for links or mastery.
        assert!(deal["id"].is_null());
        assert_eq!(deal["salePrice"], 50);
        assert_eq!(deal["originalPrice"], 100);
        assert_eq!(deal["discount"], 50);
        assert_eq!(deal["remainingStock"], 750);
        assert_eq!(deal["end"], offer_end);

        let updated = fetch(offer_end, vec![braton, trinity]).unwrap();
        let shown = super::super::activities(&updated.payload, offer_end, &stock);
        let deals = shown["vendors"]["darvo"].as_array().unwrap();
        assert_eq!(deals.len(), 1);
        assert_eq!(deals[0]["id"], "/Lotus/Powersuits/Trinity/Trinity");
        assert!(load(offer_end, |_| Err("fixture unavailable".into())).is_err());
    }

    #[test]
    fn official_sorties_and_hunts_keep_their_occurrence_at_rollover() {
        let now = 1_796_576_400_000_i64;
        let raw = json!({
            "Time": now / 1000, "ActiveMissions": [],
            "Sorties":[
                {"_id":{"$oid":"old-sortie"},"Activation":date(now-1000),"Expiry":date(now),
                    "Boss":"SORTIE_BOSS_RAPTOR","Variants":[{"node":"SolNode212","missionType":"MT_RESCUE","modifierType":"SORTIE_MODIFIER_SLASH"}]},
                {"_id":{"$oid":"new-sortie"},"Activation":date(now),"Expiry":date(now+1000),
                    "Boss":"SORTIE_BOSS_RAPTOR","Variants":[{"node":"SolNode212","missionType":"MT_RESCUE","modifierType":"SORTIE_MODIFIER_SLASH"}]},
                {"_id":{"$oid":"future-sortie"},"Activation":date(now+1000),"Expiry":date(now+2000)}
            ],
            "LiteSorties":[
                {"_id":{"$oid":"weekly-hunt"},"Activation":date(now-1000),"Expiry":date(now+2000),
                    "Boss":"SORTIE_BOSS_AMAR","Missions":[{"node":"SolNode45","missionType":"MT_EXTERMINATION"}]}
            ]
        });
        for (clock, id) in [(now - 1, "old-sortie"), (now, "new-sortie")] {
            let snapshot = load(clock, |url| match url {
                OFFICIAL => Ok(raw.clone()),
                NODES => Ok(json!({"SolNode212":{"value":"Paimon (Europa)"},"SolNode45":{"value":"Ara (Mars)"}})),
                _ => Err("offline".into()),
            }).unwrap();
            let stock = super::super::baro::stock(None);
            let shown = super::super::activities(&snapshot.payload, clock, &stock);
            let rows = shown["resets"].as_array().unwrap();
            assert!(snapshot.partial);
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0]["occurrenceId"], id);
            assert_eq!(rows[0]["missions"][0]["node"], "Paimon (Europa)");
            assert_eq!(rows[0]["missions"][0]["type"], "Rescue");
            assert_eq!(
                rows[0]["missions"][0]["modifier"],
                "Enemy Physical Enhancement: Slash"
            );
            assert_eq!(rows[1]["occurrenceId"], "weekly-hunt");
            assert_eq!(rows[1]["reward"], "Éclat d’Archonte cramoisi");
            assert_eq!(rows[1]["missions"][0]["node"], "Ara (Mars)");
        }
    }

    #[test]
    fn a_malformed_section_does_not_discard_proven_fissures_or_vendor_times() {
        let now = 1_796_575_580_000_i64;
        let raw = json!({
            "Time": now / 1000, "ActiveMissions": [{ "junk": true }],
            "VoidStorms": [
                {"_id":{"$oid":"valid"},"Node":"CrewBattleNode535","ActiveMissionTier":"VoidT2",
                    "Activation":date(now-1000),"Expiry":date(now+1000)}
            ],
            "VoidTraders":[{"Node":"MercuryHUB","Activation":date(now-1000),"Expiry":date(now+2000)}]
        });
        let snapshot = load(now, |url| match url {
            OFFICIAL => Ok(raw.clone()),
            _ => Err("offline".into()),
        })
        .unwrap();
        assert!(snapshot.partial);
        assert_eq!(snapshot.state.fissures.len(), 1);
        assert_eq!(snapshot.state.fissures[0].id, "valid");
        assert_eq!(snapshot.state.baro.unwrap().end_ms, now + 2000);
        assert!(snapshot.warning.unwrap().contains("fissures terrestres"));
    }

    #[test]
    fn official_bounties_show_exact_active_levels_without_inventing_rewards() {
        let now = 1_796_575_580_000_i64;
        let raw = json!({"ActiveMissions": [], "SyndicateMissions": [
            {"Tag":"CetusSyndicate","Activation":date(now),"Expiry":date(now+100),"Jobs":[
                {"jobType":"/Lotus/Types/Gameplay/Eidolon/Jobs/AttritionBountyExt",
                    "rewards":"/Lotus/Types/Game/MissionDecks/EidolonJobMissionRewards/TierATableCRewards",
                    "minEnemyLevel":5,"maxEnemyLevel":15,"masteryReq":0,"xpAmounts":[500,500,500]},
                {"jobType":"/Lotus/Types/Gameplay/Eidolon/Jobs/AttritionBountyLib","minEnemyLevel":100,"maxEnemyLevel":100},
                {"jobType":"/Lotus/Types/Gameplay/Eidolon/Jobs/Invalid","minEnemyLevel":99,"maxEnemyLevel":1}
            ]},
            {"Tag":"EntratiSyndicate","Activation":date(now-1000),"Expiry":date(now+100),"Jobs":[
                {"isVault":true,"locationTag":"ChamberC","minEnemyLevel":50,"maxEnemyLevel":60,"masteryReq":5}
            ]},
            {"Tag":"SolarisSyndicate","Activation":date(now+1),"Expiry":date(now+100),"Jobs":[
                {"jobType":"/Lotus/Types/Gameplay/Venus/Jobs/VenusChaosJobAssassinate","minEnemyLevel":5,"maxEnemyLevel":15}
            ]}
        ]});
        let payload = project(&raw, now, now).unwrap();
        let stock = super::super::baro::stock(None);
        let shown = super::super::activities(&payload, now, &stock);
        let bounties = shown["bounties"].as_array().unwrap();
        assert_eq!(bounties.len(), 2);
        assert_eq!(bounties[0]["id"], "CetusSyndicate");
        assert_eq!(bounties[0]["end"], now + 100);
        assert_eq!(bounties[0]["jobs"].as_array().unwrap().len(), 2);
        assert_eq!(bounties[0]["jobs"][0]["levels"], json!([5, 15]));
        assert_eq!(bounties[0]["jobs"][0]["name"], "Attrition Bounty Ext");
        assert_eq!(bounties[0]["jobs"][0]["end"], now + 100);
        assert!(bounties[0]["jobs"][0]["detail"]
            .as_str()
            .unwrap()
            .contains("Récompenses"));
        assert_eq!(bounties[0]["jobs"][0]["rewards"], json!([]));
        assert!(bounties[0]["jobs"][0]["stages"].is_null());
        assert_ne!(bounties[0]["jobs"][0]["id"], bounties[0]["jobs"][1]["id"]);
        assert_eq!(
            bounties[1]["jobs"][0]["name"],
            "Soute d’isolement · Chambre C"
        );
        assert!(bounties[1]["jobs"][0]["detail"]
            .as_str()
            .unwrap()
            .contains("rang de maîtrise 5"));
        let ended = project(&raw, now + 100, now + 100).unwrap();
        assert_eq!(ended["syndicateMissions"], json!([]));
    }

    #[test]
    fn official_circuit_recovers_both_queues_and_forecasts_only_the_active_week() {
        let start = 1_795_996_800_000_i64;
        let end = 1_796_601_600_000_i64;
        let raw = json!({"ActiveMissions":[], "EndlessXpSchedule":[{
            "Activation":date(start),"Expiry":date(end),"CategoryChoices":[
                {"Category":"EXC_NORMAL","Choices":["Excalibur","Trinity","Ember"]},
                {"Category":"EXC_HARD","Choices":["Torid","DualToxocyst","DualIchor","Miter","Atomos"]},
            ]
        }]});
        for now in [start, end - 1] {
            let mut official = raw.clone();
            official["Time"] = json!(now / 1000);
            let snapshot = load(now, |url| match url {
                world::PC_ENDPOINT => Err("offline".to_owned()),
                OFFICIAL => Ok(official.clone()),
                NODES => Ok(json!({})),
                _ => unreachable!(),
            }).unwrap();
            assert!(snapshot.partial);
            assert!(snapshot.warning.as_deref().is_some_and(|warning| warning.contains("Digital Extremes")));
            let Snapshot { payload, state, .. } = snapshot;
            assert_eq!(
                state.circuit_hard_choices,
                ["Torid", "Dual Toxocyst", "Dual Ichor", "Miter", "Atomos"]
            );
            let choices: Vec<_> = state.circuit_hard_choices.iter().map(String::as_str).collect();
            let incarnon = wfhelper_rust::incarnon::project(&Value::Null, None, &choices);
            assert_eq!(incarnon.iter().find(|row| row.name == "Torid").unwrap().circuit_weeks, Some(0));
            assert!(incarnon.iter().any(|row| row.circuit_weeks.is_some_and(|weeks| weeks > 0)));
            let calendar = super::super::circuit_calendar::plan(&payload, None);
            assert_eq!(
                calendar["normal"]["current"],
                json!(["Excalibur", "Trinity", "Ember"])
            );
            assert_eq!(
                calendar["normal"]["weeks"][1],
                json!(["Loki", "Mag", "Rhino"])
            );
            assert_eq!(calendar["steel"]["rewards"][0]["name"], "Torid");
            assert_ne!(
                payload["duviriCycle"]["expiry"],
                payload["duviriCycle"]["activation"].as_i64().unwrap() + end - start
            );
        }
        for now in [start - 1, end] {
            let payload = project(&raw, now, now).unwrap();
            assert_eq!(payload["duviriCycle"]["choices"], json!([]));
            assert!(world::parse(&payload, now)
                .unwrap()
                .circuit_hard_choices
                .is_empty());
        }
        let mut overlap = raw.clone();
        let mut second = raw["EndlessXpSchedule"][0].clone();
        second["CategoryChoices"][0]["Choices"] = json!(["Loki", "Mag", "Rhino"]);
        overlap["EndlessXpSchedule"]
            .as_array_mut()
            .unwrap()
            .push(second);
        let payload = project(&overlap, start, start).unwrap();
        assert_eq!(payload["duviriCycle"]["choices"], json!([]));
    }

    #[test]
    fn official_activities_keep_active_windows_rewards_and_signed_invasion_control() {
        let now = 1_796_575_580_000_i64;
        let raw = json!({
            "Time": now / 1000, "ActiveMissions": [],
            "Alerts":[
                {"_id":{"$oid":"live-alert"},"Activation":date(now),"Expiry":date(now+1),
                    "MissionInfo":{"location":"SolNode181","missionType":"MT_CAPTURE","minEnemyLevel":20,"maxEnemyLevel":25,
                        "missionReward":{"credits":13000,"countedItems":[{"ItemType":"/Lotus/Types/Items/Research/EnergyComponent","ItemCount":3}],
                            "items":["/Lotus/Types/Items/Research/ChemComponent"]}}},
                {"_id":{"$oid":"ended-alert"},"Activation":date(now-1000),"Expiry":date(now),
                    "MissionInfo":{"location":"SolNode181","missionType":"MT_CAPTURE"}}
            ],
            "Invasions":[
                {"Node":"SolNode181","Faction":"FC_CORPUS","DefenderFaction":"FC_GRINEER","Count":-500,"Goal":1000,
                    "Activation":date(now),"Completed":false,"LocTag":"/Lotus/Language/Menu/CorpusInvasionGeneric",
                    "AttackerReward":{"countedItems":[{"ItemType":"/Lotus/Types/Items/Research/EnergyComponent","ItemCount":3}]}},
                {"Node":"SolNode181","Faction":"FC_INFESTATION","DefenderFaction":"FC_CORPUS","Count":-250,"Goal":1000,
                    "Activation":date(now),"Completed":false},
                {"Node":"SolNode181","Faction":"FC_GRINEER","DefenderFaction":"FC_CORPUS","Count":0,"Goal":0,
                    "Activation":date(now),"Completed":false},
                {"Node":"SolNode181","Activation":date(now+1),"Completed":false},
                {"Node":"SolNode181","Activation":date(now-100),"Completed":true}
            ]
        });
        let snapshot = load(now, |url| match url {
            OFFICIAL => Ok(raw.clone()),
            NODES => Ok(json!({"SolNode181":{"value":"Adaro (Sedna)"}})),
            _ => Err("offline".into()),
        })
        .unwrap();
        assert!(snapshot.partial);
        let stock = super::super::baro::stock(None);
        let shown = super::super::activities(&snapshot.payload, now, &stock);
        assert_eq!(shown["alerts"].as_array().unwrap().len(), 1);
        assert_eq!(shown["alerts"][0]["id"], "live-alert");
        assert_eq!(shown["alerts"][0]["name"], "Adaro (Sedna)");
        assert_eq!(shown["alerts"][0]["end"], now + 1);
        assert_eq!(shown["alerts"][0]["maxLevel"], 25);
        assert_eq!(
            shown["alerts"][0]["rewards"],
            json!(["3 × Fieldron", "Injecteur de Détonite", "13000 crédits"])
        );
        let entries = shown["invasions"].as_array().unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0]["name"], "Adaro (Sedna)");
        assert_eq!(entries[0]["detail"], "Corpus Siege");
        assert_eq!(entries[0]["attackerKey"], "Corpus");
        assert_eq!(entries[0]["attackRewards"], json!(["3 × Fieldron"]));
        assert_eq!(entries[0]["progress"], 25.0);
        assert_eq!(entries[1]["progress"], 75.0);
        assert!(entries[2]["progress"].is_null());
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
            json!({"Time": now / 1000,"ActiveMissions":true,"VoidStorms":true}),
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
