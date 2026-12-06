use super::baro::Stock;
use crate::{fetch_bytes, refresh_inventory, Library};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant, UNIX_EPOCH},
};
use tauri::Manager;

const DE_WORLD: &str = "https://api.warframe.com/cdn/worldState.php";
const LEGACY_DE_WORLD: &str = "https://content.warframe.com/dynamic/worldState.php";
const ORACLE_WORLD: &str = "https://oracle.browse.wf/worldState.json";
const CHALLENGES: &str = "https://browse.wf/warframe-public-export-plus/ExportChallenges.json";

#[derive(Deserialize)]
pub(crate) struct VisibleNightwave {
    number: Option<i64>,
    start: Option<i64>,
    end: Option<i64>,
    acts: Vec<VisibleAct>,
}

#[derive(Deserialize)]
struct VisibleAct {
    id: String,
    start: i64,
    end: i64,
}

#[derive(Serialize)]
pub(crate) struct TrackerProgress {
    number: i64,
    start: i64,
    end: i64,
    standing: Option<i64>,
    acts: BTreeMap<String, ActProgress>,
}

#[derive(Serialize)]
struct ActProgress {
    end: i64,
    current: i64,
    required: i64,
}

fn tracker_progress(
    raw: &Value,
    catalog: &Value,
    inventory: &Value,
    modified: i64,
    visible: &VisibleNightwave,
    now: i64,
) -> Option<TrackerProgress> {
    use super::tracking::{integer, rows};

    let season = &raw["SeasonInfo"];
    let date = |row: &Value, key: &str| integer(&row[key]["$date"]);
    let start = date(season, "Activation")?;
    let end = date(season, "Expiry")?;
    let number = integer(&season["Season"])?;
    if Some(start) != visible.start
        || Some(end) != visible.end
        || Some(number) != visible.number
        || !(start..end).contains(&now)
        || !(start..=now).contains(&modified)
    {
        return None;
    }

    let tag = season["AffiliationTag"]
        .as_str()
        .filter(|tag| !tag.is_empty());
    let standing = tag.and_then(|tag| {
        rows(&inventory["Affiliations"])
            .find(|row| row["Tag"].as_str() == Some(tag))
            .and_then(|row| integer(&row["Standing"]))
            .filter(|&value| value >= 0)
    });

    let acts = rows(&season["ActiveChallenges"])
        .take(100)
        .filter_map(|row| {
            let act_start = date(row, "Activation")?;
            let act_end = date(row, "Expiry")?;
            if !(act_start..act_end).contains(&now) || act_start > modified {
                return None;
            }
            row["_id"]["$oid"].as_str().filter(|id| !id.is_empty())?;
            let path = row["Challenge"]
                .as_str()?
                .strip_prefix("/Lotus/Types/Challenges/Seasons/")?;
            let name = path.rsplit_once('/')?.1;
            let id = format!("{act_end}{}", name.to_ascii_lowercase());
            // WarframeStat generates the display ID from expiry and the path tail.
            // Keep it as the checklist key, joining only where the dates also agree.
            if !visible
                .acts
                .iter()
                .take(100)
                .any(|act| act.id == id && act.start == act_start && act.end == act_end)
            {
                return None;
            }
            let path = row["Challenge"].as_str()?;
            let required = integer(&catalog[path]["requiredCount"])?;
            let current = rows(&inventory["ChallengeProgress"])
                .find(|row| row["Name"].as_str() == Some(name))
                .and_then(|row| integer(&row["Progress"]))?;
            // A recurring act can keep a prior counter, including a zero after
            // completion. Only show partial progress and keep completion manual.
            (current > 0 && current < required).then_some((
                format!("nw:{id}"),
                ActProgress {
                    end: act_end,
                    current,
                    required,
                },
            ))
        })
        .collect();
    Some(TrackerProgress {
        number,
        start,
        end,
        standing,
        acts,
    })
}

struct CachedFeed {
    checked: Instant,
    raw: Value,
    catalog: Value,
}

fn public_document(url: &str, max_bytes: u64) -> Result<Value, String> {
    let bytes = fetch_bytes(url, max_bytes)?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

fn update_feed(cache: &mut Option<CachedFeed>) -> Result<&CachedFeed, String> {
    if !cache
        .as_ref()
        .is_some_and(|entry| entry.checked.elapsed() < Duration::from_secs(120))
    {
        let world = |url| -> Result<Value, String> {
            let raw = public_document(url, 4 * 1024 * 1024)?;
            if !raw["SeasonInfo"].is_object() {
                return Err("Saison des Ondes nocturnes absente du flux public.".into());
            }
            Ok(raw)
        };
        let raw = world(DE_WORLD)
            .or_else(|_| world(LEGACY_DE_WORLD))
            .or_else(|_| world(ORACLE_WORLD))?;
        // Standing uses the exact affiliation from the season itself and remains
        // available during a temporary challenge catalogue outage.
        let catalog = cache
            .take()
            .map(|prior| prior.catalog)
            .filter(Value::is_object)
            .unwrap_or_else(|| public_document(CHALLENGES, 1024 * 1024).unwrap_or(Value::Null));
        *cache = Some(CachedFeed {
            checked: Instant::now(),
            raw,
            catalog,
        });
    }
    cache
        .as_ref()
        .ok_or_else(|| "Saison des Ondes nocturnes indisponible.".into())
}

#[tauri::command]
pub(crate) async fn nightwave_tracker(
    app: tauri::AppHandle,
    visible: VisibleNightwave,
) -> Result<Option<TrackerProgress>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        static CACHE: Mutex<Option<CachedFeed>> = Mutex::new(None);
        let state = app.state::<Mutex<Library>>();
        {
            let mut library = state.lock().map_err(|error| error.to_string())?;
            let _ = refresh_inventory(&mut library);
            if visible.number.is_none() || library.inventory.modified().is_none() {
                return Ok(None);
            }
        }
        let mut cache = CACHE.lock().map_err(|error| error.to_string())?;
        let feed = update_feed(&mut cache)?;
        let library = state.lock().map_err(|error| error.to_string())?;
        let inventory = &library.inventory;
        let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
        Ok(inventory.modified().and_then(|modified| {
            tracker_progress(
                &feed.raw,
                &feed.catalog,
                inventory.snapshot(),
                modified.duration_since(UNIX_EPOCH).ok()?.as_millis() as i64,
                &visible,
                now,
            )
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

const PERMANENT: &str = include_str!("nightwave-permanent.json");
static PERMANENT_REFERENCE: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
    serde_json::from_str(PERMANENT).expect("nightwave permanent reference")
});

pub(super) fn offerings(value: &Value, stock: &Stock) -> Result<Value, String> {
    let invalid = "Catalogue des Ondes nocturnes indisponible.";
    let generated = value["generatedAt"]
        .as_i64()
        .filter(|time| (1..=8_640_000_000_000_000).contains(time))
        .ok_or(invalid)?;
    let tabs = value["tabs"]
        .as_array()
        .filter(|tabs| tabs.len() <= 12)
        .ok_or(invalid)?;
    if value["ok"].as_bool() != Some(true) {
        return Err(invalid.into());
    }
    let mut groups = Vec::new();
    for tab in tabs {
        let sections = tab["sections"]
            .as_array()
            .filter(|rows| rows.len() <= 40)
            .ok_or(invalid)?;
        let mut grouped_sections = Vec::new();
        for section in sections {
            let category = name(&section["name"]).ok_or(invalid)?;
            let section_price = credits(&section["creds"]);
            let items = section["items"]
                .as_array()
                .filter(|items| items.len() <= 120)
                .ok_or(invalid)?;
            let mut rows = Vec::with_capacity(items.len());
            for item in items {
                let quantity = item["quantity"]
                    .as_u64()
                    .filter(|quantity| (1..=100_000).contains(quantity));
                let label = name(&item["name"]).ok_or(invalid)?;
                let reference = super::rows(&PERMANENT_REFERENCE["items"]).find(|row| {
                    name(&row["name"]).is_some_and(|known| known.eq_ignore_ascii_case(label))
                });
                let id = crate::wiki_view::exact_item_id(label)
                    .or_else(|| reference.and_then(|row| row["uniqueName"].as_str()));
                let mut offer = json!({
                    "name": label,
                    "creds": credits(&item["creds"]).or(section_price),
                    "always": item["always"].as_bool(),
                    "quantity": quantity,
                });
                add_item_detail(&mut offer, id, stock);
                rows.push(offer);
            }
            if !rows.is_empty() {
                grouped_sections
                    .push(json!({"name": category, "creds": section_price, "items": rows}));
            }
        }
        if !grouped_sections.is_empty() {
            groups.push(
                json!({"name": name(&tab["name"]).ok_or(invalid)?, "sections": grouped_sections}),
            );
        }
    }
    if groups.is_empty() {
        return Err(invalid.into());
    }
    // The wiki pool has no season key. Upstream only presents it during the
    // active season named by the reviewed reference, just like the offline list.
    Ok(json!({
        "generatedAt": generated,
        "seasonName": PERMANENT_REFERENCE["seasonName"],
        "seasonAffiliation": PERMANENT_REFERENCE["seasonAffiliationTag"],
        "groups": groups,
    }))
}

fn add_item_detail(offer: &mut Value, id: Option<&str>, stock: &Stock) {
    let Some(id) = id else { return };
    let item = crate::item_catalog::presentation(id);
    offer["id"] = json!(id);
    if item.name != id.rsplit('/').next().unwrap_or(id) {
        offer["label"] = json!(item.name);
    }
    offer["image"] = json!(item.image);
    offer["fallbackImage"] = json!(item.fallback_image);
    offer["owned"] = json!(stock.owns(id));
}

pub(super) fn permanent_offerings(stock: &Stock) -> Value {
    let items = super::rows(&PERMANENT_REFERENCE["items"])
        .map(|row| {
            let mut offer = json!({
                "name": row["name"], "creds": row["creds"],
                "always": true, "quantity": row["quantity"],
            });
            add_item_detail(&mut offer, name(&row["uniqueName"]), stock);
            if offer["image"].is_null() {
                if let Some(image_of) = name(&row["imageOf"]) {
                    let stand_in = crate::item_catalog::presentation(image_of);
                    offer["image"] = json!(stand_in.image);
                    offer["fallbackImage"] = json!(stand_in.fallback_image);
                }
            }
            offer
        })
        .collect::<Vec<_>>();
    json!({
        "generatedAt": PERMANENT_REFERENCE["updatedAt"],
        "seasonName": PERMANENT_REFERENCE["seasonName"],
        "seasonAffiliation": PERMANENT_REFERENCE["seasonAffiliationTag"],
        "fallback": true,
        "groups": [{"name": "Offres permanentes",
            "sections": [{"name": "Offres permanentes", "creds": null, "items": items}]}],
    })
}

fn name(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty() && name.chars().count() <= 120)
}

fn credits(value: &Value) -> Option<u64> {
    value.as_u64().filter(|price| (1..=1000).contains(price))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_joins_exact_current_season_and_act_without_inferring_completion() {
        let season_start = 1_000;
        let act_start = 2_000;
        let now = 3_000;
        let act_end = 4_000;
        let season_end = 5_000;
        let path = "/Lotus/Types/Challenges/Seasons/Daily/SeasonDailyExample";
        let raw = json!({"SeasonInfo": {
            "Season": 18, "AffiliationTag": "RadioLegionIntermission16Syndicate",
            "Activation": {"$date": {"$numberLong": season_start.to_string()}},
            "Expiry": {"$date": {"$numberLong": season_end.to_string()}},
            "ActiveChallenges": [{
                "_id": {"$oid":"001900170000000000000236"},
                "Challenge": path,
                "Activation": {"$date": {"$numberLong": act_start.to_string()}},
                "Expiry": {"$date": {"$numberLong": act_end.to_string()}}
            }]
        }});
        let catalog = json!({ (path): { "requiredCount": 150 } });
        let mut inventory = json!({
            "Affiliations": [
                {"Tag":"RadioLegionIntermission15Syndicate","Standing":5000},
                {"Tag":"RadioLegionIntermission16Syndicate","Standing":{"$numberLong":"0"}}
            ],
            "ChallengeProgress":[{"Name":"SeasonDailyExample","Progress":25}],
            "SeasonChallengeHistory":[{"Name":"SeasonDailyExample","ChallengeProgress":150}]
        });
        let active = VisibleNightwave {
            number: Some(18),
            start: Some(season_start),
            end: Some(season_end),
            acts: vec![VisibleAct {
                id: String::from("4000seasondailyexample"),
                start: act_start,
                end: act_end,
            }],
        };
        let report = tracker_progress(&raw, &catalog, &inventory, now - 1, &active, now).unwrap();
        assert_eq!(
            (report.number, report.start, report.end),
            (18, season_start, season_end)
        );
        assert_eq!(report.standing, Some(0));
        assert_eq!(report.acts["nw:4000seasondailyexample"].current, 25);
        assert_eq!(report.acts["nw:4000seasondailyexample"].required, 150);
        assert!(
            tracker_progress(&raw, &catalog, &inventory, act_start - 1, &active, now)
                .unwrap()
                .acts
                .is_empty()
        );
        assert!(
            tracker_progress(&raw, &catalog, &inventory, now - 1, &active, act_end)
                .unwrap()
                .acts
                .is_empty()
        );
        assert!(
            tracker_progress(&raw, &catalog, &inventory, now - 1, &active, season_end).is_none()
        );
        inventory["ChallengeProgress"][0]["Progress"] = Value::from(150);
        assert!(
            tracker_progress(&raw, &catalog, &inventory, now - 1, &active, now)
                .unwrap()
                .acts
                .is_empty()
        );
        let mut mismatched = active;
        mismatched.acts[0].id = String::from("4000notthesameact");
        assert!(
            tracker_progress(&raw, &catalog, &inventory, now - 1, &mismatched, now)
                .unwrap()
                .acts
                .is_empty()
        );
        mismatched.number = Some(19);
        assert!(tracker_progress(&raw, &catalog, &inventory, now - 1, &mismatched, now).is_none());
    }

    #[test]
    fn offering_pool_keeps_category_cost_and_unknown_availability() {
        let document = json!({"ok": true,"generatedAt": 1796535172716i64,"tabs":[
            {"name":"Offerings","sections":[{"name":"Sample","creds":20,"items":[
                {"name":"First","always":true,"creds":15,"quantity":1},
                {"name":"Second","always":false,"creds":null,"quantity":3},
                {"name":"Third","creds":null}
            ]}]}
        ]});
        let stock = super::super::baro::stock(None);
        let online = offerings(&document, &stock).unwrap();
        assert_eq!(
            online["seasonAffiliation"],
            PERMANENT_REFERENCE["seasonAffiliationTag"]
        );
        let section = &online["groups"][0]["sections"][0];
        assert_eq!(section["creds"], 20);
        assert_eq!(section["name"], "Sample");
        let rows = &section["items"];
        assert_eq!(rows[0]["creds"], 15);
        assert_eq!(rows[1]["creds"], 20);
        assert_eq!(rows[1]["quantity"], 3);
        assert_eq!(rows[1]["always"], false);
        assert!(rows[2]["always"].is_null());
        assert!(offerings(&json!({"ok":true,"generatedAt":100,"tabs":[]}), &stock).is_err());
        let fallback = permanent_offerings(&stock);
        assert_eq!(fallback["fallback"], true);
        let reference = fallback["groups"][0]["sections"][0]["items"]
            .as_array()
            .unwrap();
        assert!(reference
            .iter()
            .all(|row| row["always"] == true && row["owned"].is_null()));
        assert!(
            reference
                .iter()
                .any(|row| row["id"]
                    == "/Lotus/Types/Recipes/WarframeRecipes/TrapperChassisBlueprint")
        );
    }
}
