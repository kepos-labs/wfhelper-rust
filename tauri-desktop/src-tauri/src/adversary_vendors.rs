#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wfhelper_rust::world::parse_time;

    #[test]
    fn rotations_use_exact_utc_edges_and_hide_expired_or_invalid_bonus_rows() {
        let boundary = parse_time("2025-03-22T00:00:00Z").unwrap();
        let feed = json!({
            "ok": true, "source":"wiki", "generatedAt":boundary - 1000,
            "coda": {"batch":"A","items":[{"name":"Coda Hema","element":"Heat","bonus":48.2}]},
            "codaNext": {"batch":"B","items":[
                {"name":"Coda Bassocyst","element":"Radiation","bonus":39},
                {"name":"Coda Bubonico","element":"Unknown","bonus":37}
            ]},
            "tenet": {"items":[{"name":"Tenet Ferrox","element":"Cold","bonus":44.4}]}
        });
        let before = snapshot(&feed, None, boundary - 1);
        assert_eq!(before["coda"]["batch"], "A");
        assert_eq!(before["coda"]["end"], boundary);
        assert_eq!(before["coda"]["weapons"][0]["bonus"], 48.2);
        let after = snapshot(&feed, None, boundary);
        assert_eq!(after["coda"]["batch"], "B");
        assert_eq!(after["coda"]["end"], boundary + PERIOD);
        assert_eq!(after["coda"]["weapons"].as_array().unwrap().len(), 7);
        assert_eq!(after["coda"]["weapons"][0]["element"], "Radiation");
        assert!(after["coda"]["weapons"][1]["bonus"].is_null());
        assert!(after["tenet"]["weapons"][2]["owned"].is_null());
        let ownership = [("LongGuns".to_owned(), TENET[2].id.to_owned(), 1)];
        let after = snapshot(&feed, Some(&ownership), boundary);
        assert_eq!(after["tenet"]["weapons"][2]["owned"], true);
        assert_eq!(after["tenet"]["weapons"][0]["owned"], false);
        let tenet_reset = after["tenet"]["end"].as_i64().unwrap();
        let next_tenet = snapshot(&feed, None, tenet_reset);
        assert!(next_tenet["tenet"]["weapons"][2]["bonus"].is_null());
        assert_eq!(next_tenet["tenet"]["weapons"].as_array().unwrap().len(), 5);
        assert!(snapshot(&feed, None, boundary + MAX_AGE)["coda"]["weapons"][0]["bonus"].is_null());
    }

    #[test]
    fn both_coda_batches_and_the_tenet_roster_resolve_exact_catalog_icons() {
        let all: Vec<_> = [TENET, CODA_A, CODA_B].into_iter().flatten().collect();
        let ids: std::collections::BTreeSet<_> = all.iter().map(|weapon| weapon.id).collect();
        assert_eq!(all.len(), 19);
        assert_eq!(ids.len(), all.len());
        for id in ids {
            let item = item_catalog::presentation(id);
            assert_ne!(item.name, id.rsplit('/').next().unwrap(), "{id}");
            assert!(item.image.is_some(), "{id}");
        }
    }
}
use crate::{fetch_bytes, item_catalog, refresh_inventory, Library};
use serde_json::{json, Value};
use std::{
    sync::Mutex,
    time::{Duration, Instant, UNIX_EPOCH},
};
use tauri::Manager;

const ENDPOINT: &str = "https://api.wfhelper.com/v1/adversary-vendors";
const PERIOD: i64 = 4 * 86_400_000;
const MAX_AGE: i64 = 24 * 60 * 60 * 1000;
const TENET_EPOCH: i64 = 1_449_100_800_000; // 2015-12-03 UTC
const CODA_EPOCH: i64 = 1_742_256_000_000; // 2025-03-18 UTC, batch A

struct Weapon {
    english_name: &'static str,
    id: &'static str,
}

macro_rules! stock {
    ($($name:literal => $id:literal),+ $(,)?) => {
        &[$(Weapon { english_name: $name, id: concat!("/Lotus/Weapons/", $id) }),+]
    };
}

const TENET: &[Weapon] = stock! {
    "Tenet Agendus" => "Corpus/Melee/ShieldAndSword/CrpHammerShield/CrpHammerShield",
    "Tenet Exec" => "Tenno/Melee/Swords/CrpBigSlash/CrpBigSlash",
    "Tenet Ferrox" => "Corpus/BoardExec/Primary/CrpBEFerrox/CrpBEFerrox",
    "Tenet Grigori" => "Corpus/Melee/CrpBriefcaseScythe/CrpBriefcaseScythe",
    "Tenet Livia" => "Corpus/Melee/CrpBriefcase2HKatana/CrpBriefcase2HKatana",
};
const CODA_A: &[Weapon] = stock! {
    "Coda Hema" => "Infested/InfestedLich/LongGuns/CodaHema",
    "Coda Sporothrix" => "Infested/InfestedLich/LongGuns/CodaSporothrix",
    "Coda Catabolyst" => "Infested/InfestedLich/Pistols/CodaCatabolyst",
    "Coda Pox" => "Infested/InfestedLich/Pistols/CodaPox",
    "Dual Coda Torxica" => "Infested/InfestedLich/Pistols/1999InfSporePistol/1999InfSporePistolWeapon",
    "Coda Mire" => "Infested/InfestedLich/Melee/CodaMire",
    "Coda Motovore" => "Infested/InfestedLich/Melee/InfestedHammer/InfLichHammerWeapon",
};
const CODA_B: &[Weapon] = stock! {
    "Coda Bassocyst" => "Infested/InfestedLich/LongGuns/1999InfShotgun/1999InfShotgunWeapon",
    "Coda Bubonico" => "Infested/InfestedLich/LongGuns/CodaBubonico/CodaBubonicoCannon",
    "Coda Synapse" => "Infested/InfestedLich/LongGuns/CodaSynapse",
    "Coda Tysis" => "Infested/InfestedLich/Pistols/CodaTysis",
    "Coda Caustacyst" => "Infested/InfestedLich/Melee/CodaCaustacyst/CodaCaustacyst",
    "Coda Hirudo" => "Infested/InfestedLich/Melee/CodaHirudo",
    "Coda Pathocyst" => "Infested/InfestedLich/Melee/CodaPathocyst/CodaPathocyst",
};

const ELEMENTS: &[&str] = &[
    "Impact",
    "Puncture",
    "Slash",
    "Heat",
    "Cold",
    "Electricity",
    "Toxin",
    "Blast",
    "Corrosive",
    "Gas",
    "Magnetic",
    "Radiation",
    "Viral",
];

fn rotation(now: i64, anchor: i64) -> (i64, i64) {
    let index = (now - anchor).div_euclid(PERIOD);
    (index, anchor + (index + 1) * PERIOD)
}

pub(super) fn windows(now: i64) -> (i64, i64) {
    (rotation(now, TENET_EPOCH).1, rotation(now, CODA_EPOCH).1)
}

fn wiki_bonus(feed: &Value, name: &str) -> Option<(&'static str, f64)> {
    let mut matching = feed.as_array()?.iter().take(20).filter(|row| {
        row["name"]
            .as_str()
            .is_some_and(|display| display.trim().eq_ignore_ascii_case(name))
    });
    let (Some(row), None) = (matching.next(), matching.next()) else {
        return None;
    };
    let element = row["element"].as_str()?.trim();
    let element = ELEMENTS
        .iter()
        .copied()
        .find(|valid| valid.eq_ignore_ascii_case(element))?;
    let bonus = row["bonus"]
        .as_f64()
        .filter(|bonus| (0.0..=100.0).contains(bonus))?;
    Some((element, (bonus * 10.0).round() / 10.0))
}

fn snapshot(feed: &Value, inventory: Option<&[(String, String, u64)]>, now: i64) -> Value {
    let (coda_index, coda_end) = rotation(now, CODA_EPOCH);
    let (batch, coda_stock) = if coda_index.rem_euclid(2) == 0 {
        ("A", CODA_A)
    } else {
        ("B", CODA_B)
    };
    let (_, tenet_end) = rotation(now, TENET_EPOCH);
    let generated = feed["generatedAt"]
        .as_i64()
        .filter(|&time| (now - MAX_AGE..=now).contains(&time))
        .filter(|_| feed["ok"] == true && feed["source"] == "wiki");
    let coda_rows = generated.and_then(|time| {
        let reported_index = rotation(time, CODA_EPOCH).0;
        // The worker carries two batches. Its previous batch is still usable
        // across a single flip only when its advertised next batch is active.
        [
            (&feed["coda"], reported_index),
            (&feed["codaNext"], reported_index + 1),
        ]
        .into_iter()
        .find(|(row, index)| *index == coda_index && row["batch"] == batch)
        .map(|(row, _)| &row["items"])
        .or_else(|| {
            (reported_index + 1 == coda_index && feed["coda"]["batch"] == batch)
                .then_some(&feed["coda"]["items"])
        })
    });
    let tenet_rows = generated
        .filter(|&time| time >= tenet_end - PERIOD)
        .map(|_| &feed["tenet"]["items"]);
    let items = |stock: &[Weapon], wiki: Option<&Value>| -> Vec<Value> {
        stock.iter().map(|weapon| {
            let meta = item_catalog::presentation(weapon.id);
            let bonus = wiki.and_then(|rows| wiki_bonus(rows, weapon.english_name));
            json!({
                "id": weapon.id,
                "name": meta.name,
                "wikiName": weapon.english_name,
                "image": meta.image,
                "fallbackImage": meta.fallback_image,
                "owned": inventory.map(|rows| rows.iter().any(|(_, id, count)| id == weapon.id && *count > 0)),
                "element": bonus.map(|(element, _)| element),
                "bonus": bonus.map(|(_, bonus)| bonus),
            })
        }).collect()
    };
    json!({
        "generated": generated,
        "coda": {"batch": batch, "end": coda_end, "weapons": items(coda_stock, coda_rows)},
        "tenet": {"end": tenet_end, "weapons": items(TENET, tenet_rows)},
    })
}

#[tauri::command]
pub(crate) async fn adversary_vendor_snapshot(app: tauri::AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        static CACHE: Mutex<Option<(Instant, Value)>> = Mutex::new(None);
        let mut feed = CACHE.lock().map_err(|error| error.to_string())?;
        if !feed
            .as_ref()
            .is_some_and(|(checked, _)| checked.elapsed() < Duration::from_secs(5 * 60))
        {
            let fetched: Option<Value> = fetch_bytes(ENDPOINT, 128 * 1024)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok());
            let payload = fetched
                .filter(|value| value["ok"] == true && value["source"] == "wiki")
                .or_else(|| feed.take().map(|(_, value)| value))
                .unwrap_or(Value::Null);
            *feed = Some((Instant::now(), payload));
        }
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let _ = refresh_inventory(&mut library);
        let rows = library
            .inventory
            .modified()
            .map(|_| library.inventory.rows.as_slice());
        let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
        let payload = feed.as_ref().map_or(&Value::Null, |(_, payload)| payload);
        Ok(snapshot(payload, rows, now))
    })
    .await
    .map_err(|error| error.to_string())?
}
