use crate::{fetch_bytes, item_catalog, refresh_inventory, source_time, Library};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::Mutex, time::UNIX_EPOCH};
use tauri::Manager;
use wfhelper_rust::{foundry, syndicates, world};

#[path = "arbitrations.rs"]
pub(crate) mod arbitrations;
#[path = "baro.rs"]
mod baro;

#[path = "nightwave.rs"]
pub(crate) mod nightwave;

#[path = "bounty_stages.rs"]
mod bounty_stages;

#[path = "world_vendors.rs"]
pub(crate) mod vendors;

#[path = "world_circuit.rs"]
mod circuit_calendar;

#[path = "world_tracking.rs"]
pub(crate) mod tracking;

#[path = "world_weekly.rs"]
mod weekly;

#[path = "world_source.rs"]
mod source;

#[path = "fissure_notifications.rs"]
pub(crate) mod fissure_notifications;

pub(super) fn incarnon_circuit(now: i64) -> Result<(Vec<String>, Option<String>), String> {
    let snapshot = source::fetch(now)?;
    Ok((snapshot.state.circuit_hard_choices, snapshot.warning))
}

#[tauri::command]
pub async fn nightwave_offerings(app: tauri::AppHandle, offline: Option<bool>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let library = app.state::<Mutex<Library>>();
        let stock = library.lock().ok().map_or_else(|| baro::stock(None), |mut library| {
            let usable = refresh_inventory(&mut library).is_ok();
            let inventory = &library.inventory;
            baro::stock(source_time(inventory).filter(|_| usable).map(|_| inventory.snapshot()))
        });
        if offline.unwrap_or(false) {
            return Ok(nightwave::permanent_offerings(&stock));
        }
        let bytes = fetch_bytes("https://api.wfhelper.com/v1/nightwave-offerings", 512 * 1024)?;
        let payload = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        nightwave::offerings(&payload, &stock)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn baro_catalog(
    app: tauri::AppHandle,
    reload: bool,
    query: Option<String>,
    exclude: Option<Vec<String>>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(query) = query {
            let exclude = exclude.unwrap_or_default();
            if query.len() > 320 || exclude.len() > 500 || exclude.iter().any(|id| id.len() > 512) {
                return Err("Recherche dans le catalogue Baro invalide.".into());
            }
            return Ok(json!({"candidates": item_catalog::favorite_candidates(&query, &exclude)}));
        }
        static HISTORY: Mutex<Option<baro::History>> = Mutex::new(None);
        let state = app.state::<Mutex<Library>>();
        let (stock, inventory_warning) = {
            let mut library = state.lock().map_err(|error| error.to_string())?;
            let warning = refresh_inventory(&mut library).err();
            let inventory = &library.inventory;
            (
                baro::stock(source_time(inventory).map(|_| inventory.snapshot())),
                warning,
            )
        };
        let mut history = HISTORY.lock().map_err(|error| error.to_string())?;
        let fetch = reload || history.is_none();
        let cache = app.path().app_cache_dir().ok().map(|directory| directory.join("baro-history.json"));
        let mut history_warning = None;
        if history.is_none() {
            if let Some(path) = &cache {
                match baro::read_history(path) {
                    Ok(cached) => *history = cached,
                    Err(error) => history_warning = Some(error),
                }
            }
        }
        if fetch {
            let last_update = history.as_ref().map(|prior| prior.updated);
            match fetch_bytes("https://api.wfhelper.com/v1/baro-history", baro::HISTORY_LIMIT)
                .and_then(|bytes| baro::updated_history(cache.as_deref(), &bytes, last_update)) {
                Ok((data, warning)) => {
                    *history = Some(data);
                    history_warning = warning;
                }
                Err(error) => history_warning = Some(error),
            }
        }
        let history = history.as_ref().map(|prior| {
            let mut enriched = prior.clone();
            for offer in &mut enriched.rows {
                offer.owned = stock.owns(&offer.id);
            }
            enriched
        });
        Ok(json!({
            "history": history, "stock": stock, "inventoryWarning": inventory_warning,
            "historyWarning": history_warning,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn arbitration_schedule(app: tauri::AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (rows, warning) = arbitrations::public_schedule()?;
        let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
        crate::arbitration_reminders::register_schedule(&app, &rows, now);
        Ok(json!({"source": now, "rows": rows, "warning": warning}))
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn world_snapshot(app: tauri::AppHandle, window: tauri::WebviewWindow) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as i64;
        bounty_stages::refresh_oracle(now);
        let source::Snapshot { payload, state, partial, warning } = source::fetch(now)?;
        if window.label() == "main" && !partial {
            fissure_notifications::observe_world_alerts(&state, &payload, now);
        }
        let cycles: Vec<_> = state.cycles.iter().map(|cycle| cycle_row(cycle, &payload)).collect();
        let fissures: Vec<_> = state.fissures.into_iter().map(|fissure| {
            let mode = match fissure.mode {
                world::FissureMode::Normal => "Normale",
                world::FissureMode::SteelPath => "Route de l’Acier",
                world::FissureMode::VoidStorm => "Tempête du Néant",
                world::FissureMode::SteelPathStorm => "Tempête · Route de l’Acier",
            };
            json!({"id": fissure.id, "node": fissure.node, "mission": fissure.mission, "tier": fissure.tier, "mode": mode, "end": fissure.end_ms})
        }).collect();
        let baro = state.baro.map(|baro| {
            let inventory = baro::live(&payload["voidTrader"]["inventory"]);
            json!({"name": baro.character, "location": baro.location, "start": baro.start_ms, "end": baro.end_ms, "inventory": inventory})
        });
        let library = app.state::<Mutex<Library>>();
        let (stock, circuit_calendar) = library.lock().ok().map_or_else(
            || (baro::stock(None), circuit_calendar::plan(&payload, None)),
            |mut library| {
                let usable = refresh_inventory(&mut library).is_ok();
                let inventory = &library.inventory;
                let snapshot = source_time(inventory).filter(|_| usable).map(|_| inventory.snapshot());
                let stock = baro::stock(snapshot.filter(|_| currently_available(&payload["vaultTrader"], now)));
                (stock, circuit_calendar::plan(&payload, snapshot))
            },
        );
        let catalog_ready = crate::equipment_catalog::active().is_some();
        let mut current_activities = activities(&payload, now, &stock);
        if let (Some(oracle), Some(bounties)) =
            (bounty_stages::cached_oracle(now), current_activities["bounties"].as_array_mut())
        {
            let extra = bounty_stages::oracle_groups(&oracle, bounties, now);
            bounties.extend(extra);
        }
        current_activities["circuitCalendar"] = circuit_calendar;
        let snapshot = json!({
            "source": state.source_timestamp_ms, "partial": partial, "warning": warning,
            "cycles": cycles, "fissures": fissures,
            "circuit": state.circuit_hard_choices, "baro": baro,
            "activities": current_activities, "catalogReady": catalog_ready,
        });
        Ok(snapshot)
    }).await.map_err(|error| error.to_string())?
}

fn cycle_labels(kind: world::CycleKind) -> (&'static str, &'static str) {
    match kind {
        world::CycleKind::Earth => ("earth", "Terre"),
        world::CycleKind::Cetus => ("cetus", "Cetus"),
        world::CycleKind::OrbVallis => ("vallis", "Vallée Orbis"),
        world::CycleKind::Cambion => ("cambion", "Puy de Cambion"),
        world::CycleKind::Duviri => ("duviri", "Duviri"),
    }
}

fn cycle_row(cycle: &world::Cycle, payload: &Value) -> Value {
    let (kind, name) = cycle_labels(cycle.kind);
    let next_phase = if cycle.kind == world::CycleKind::Duviri {
        text(&payload["duviriCycle"]["nextState"])
    } else {
        None
    };
    json!({"kind": kind, "name": name, "phase": cycle.state, "nextPhase": next_phase,
        "start": cycle.start_ms, "end": cycle.end_ms})
}

fn text(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn rewards(value: &Value) -> Vec<String> {
    let counted: Vec<_> = rows(&value["countedItems"])
        .filter_map(|row| {
            let label = text(&row["type"]).or_else(|| text(&row["key"]))?;
            Some(match row["count"].as_u64() {
                Some(count) if count > 1 => format!("{count} × {label}"),
                _ => label.to_owned(),
            })
        })
        .collect();
    let mut names = if counted.is_empty() {
        rows(&value["items"])
            .filter_map(text)
            .map(str::to_owned)
            .collect()
    } else {
        counted
    };
    if let Some(credits) = value["credits"].as_u64().filter(|&credits| credits > 0) {
        names.push(format!("{credits} crédits"));
    }
    names
}

fn time(value: &Value) -> Option<i64> {
    world::time_value(value)
}

fn currently_available(entry: &Value, now: i64) -> bool {
    let active = entry
        .get("activation")
        .filter(|value| !value.is_null())
        .is_none_or(|value| time(value).is_some_and(|start| start <= now));
    let unexpired = entry
        .get("expiry")
        .filter(|value| !value.is_null())
        .is_none_or(|value| time(value).is_some_and(|end| now < end));
    active && unexpired
}

fn activities(payload: &Value, now: i64, stock: &baro::Stock) -> Value {
    let alerts: Vec<_> = rows(&payload["alerts"])
        .filter(|row| currently_available(row, now))
        .filter_map(|row| {
            let mission = &row["mission"];
            let levels = mission["minEnemyLevel"].as_u64().zip(mission["maxEnemyLevel"].as_u64())
                .filter(|(min, max)| *min > 0 && min <= max);
            Some(json!({
                "id": text(&row["id"]),
                "name": text(&mission["node"])?,
                "detail": text(&mission["type"]),
                "start": time(&row["activation"]),
                "end": time(&row["expiry"]),
                "rewards": rewards(&mission["reward"]),
                "minLevel": levels.map(|(min, _)| min),
                "maxLevel": levels.map(|(_, max)| max),
            }))
        })
        .collect();
    let events: Vec<_> = rows(&payload["events"])
        .filter(|row| currently_available(row, now))
        .filter_map(|row| {
            Some(json!({
                "name": text(&row["description"])?,
                "location": text(&row["node"]),
                "detail": text(&row["tooltip"]),
                "end": time(&row["expiry"]),
                "rewards": rows(&row["rewards"]).flat_map(rewards).collect::<Vec<_>>(),
            }))
        })
        .collect();
    let invasions: Vec<_> = rows(&payload["invasions"])
        .filter(|row| row["completed"].as_bool() != Some(true))
        .filter_map(|row| Some(json!({
            "name": text(&row["node"])?,
            "detail": text(&row["desc"]),
            "progress": row["completion"].as_f64().filter(|value| (0.0..=100.0).contains(value)),
            "attacker": text(&row["attacker"]["faction"]),
            "defender": text(&row["defender"]["faction"]),
            "attackerKey": text(&row["attacker"]["factionKey"]),
            "defenderKey": text(&row["defender"]["factionKey"]),
            "attackRewards": rewards(&row["attacker"]["reward"]),
            "defendRewards": rewards(&row["defender"]["reward"]),
        }))).collect();
    let bounties: Vec<_> = rows(&payload["syndicateMissions"])
        .filter(|row| currently_available(row, now))
        .filter_map(|row| {
            let name = text(&row["syndicate"])?;
            let jobs: Vec<_> = rows(&row["jobs"])
                .filter(|job| currently_available(job, now))
                .filter_map(|job| {
                    let mut pool: Vec<_> = rows(&job["rewardPool"]).filter_map(text).collect();
                    pool.sort_unstable();
                    pool.dedup();
                    let stages = bounty_stages::verified_stages(job, &pool);
                    Some(json!({
                        "name": text(&job["type"]).or_else(|| text(&job["typeKey"]))?,
                        "id": text(&job["id"]),
                        "detail": text(&job["challengeDesc"]),
                        "levels": job["enemyLevels"].as_array(),
                        "start": time(&job["activation"]),
                        "end": time(&job["expiry"]).or_else(|| time(&row["expiry"])),
                        "rewards": pool,
                        "rewardCatalogue": bounty_stages::reward_catalogue(&pool),
                        "stages": stages,
                    }))
                })
                .collect();
            (!jobs.is_empty()).then(|| json!({
                "name": name, "id": text(&row["syndicateKey"]).unwrap_or(name),
                "end": time(&row["expiry"]), "jobs": jobs,
            }))
        })
        .collect();
    let nightwave: Vec<_> = rows(&payload["nightwave"]["activeChallenges"])
        .filter(|row| currently_available(row, now))
        .filter_map(|row| {
            Some(json!({
                "id": text(&row["id"]),
                "name": text(&row["title"])?,
                "detail": text(&row["desc"]),
                "points": row["reputation"].as_u64(),
                "start": time(&row["activation"]),
                "end": time(&row["expiry"]),
                "daily": row["isDaily"].as_bool(),
                "elite": row["isElite"].as_bool(),
            }))
        })
        .collect();

    let mut resets: Vec<_> = [("sortie", "Sortie"), ("archonHunt", "Chasse à l’Archonte")]
        .into_iter()
        .filter_map(|(id, name)| {
            let entry = &payload[id];
            let end = time(&entry["expiry"])?;
            if !currently_available(entry, now) {
                return None;
            }
            // WFCD uses variants for Sortie and missions for Archon Hunt.
            let missions = entry["variants"]
                .as_array()
                .filter(|variants| !variants.is_empty())
                .map_or(&entry["missions"], |_| &entry["variants"]);
            let missions: Vec<_> = rows(missions)
                .filter_map(|row| {
                    Some(json!({
                        "node": text(&row["node"])?,
                        "type": text(&row["missionType"]).or_else(|| text(&row["mission"])).or_else(|| text(&row["type"])),
                        "modifier": text(&row["modifier"]),
                    }))
                })
                .collect();
            let boss = text(&entry["boss"]);
            let reward = match (id, boss.map(str::to_ascii_lowercase).as_deref()) {
                ("archonHunt", Some("archon boreal" | "boreal" | "sortie_boss_boreal")) =>
                    Some("Éclat d’Archonte azur"),
                ("archonHunt", Some("archon nira" | "nira" | "sortie_boss_nira")) =>
                    Some("Éclat d’Archonte ambre"),
                ("archonHunt", Some("archon amar" | "amar" | "sortie_boss_amar")) =>
                    Some("Éclat d’Archonte cramoisi"),
                _ => None,
            };
            Some(json!({
                "id": id, "name": name, "boss": boss, "reward": reward, "end": end,
                "start": time(&entry["activation"]), "occurrenceId": text(&entry["id"]),
                "missions": missions,
            }))
        })
        .collect();
    for entry in rows(&payload["archimedeas"]) {
        let kind = text(&entry["typeKey"]).or_else(|| text(&entry["type"])).unwrap_or_default();
        let kind: String = kind.chars().filter(|ch| !ch.is_whitespace()).collect();
        let (id, name) = match kind.as_str() {
            "CT_LAB" => ("archimedeaLab", "Archimédée Profonde"),
            "CT_HEX" => ("archimedeaHex", "Archimédée Temporelle"),
            _ => continue,
        };
        let Some(end) = time(&entry["expiry"]).filter(|_| currently_available(entry, now)) else {
            continue;
        };
        let missions: Vec<_> = rows(&entry["missions"]).filter_map(|row| Some(json!({
            "type": text(&row["missionType"])?,
            "node": text(&row["faction"]),
            "modifier": text(&row["deviation"]["name"]),
        }))).collect();
        resets.push(json!({"id": id, "name": name, "start": time(&entry["activation"]), "end": end, "missions": missions}));
    }
    let reward = &payload["steelPath"]["currentReward"];
    let steel = text(&reward["name"]).map(|name| json!({
        "name": name, "cost": reward["cost"].as_u64(), "end": time(&payload["steelPath"]["expiry"]),
    }));
    let circuit: Vec<_> = rows(&payload["duviriCycle"]["choices"])
        .filter(|row| text(&row["category"]) == Some("normal"))
        .flat_map(|row| rows(&row["choices"]).filter_map(text))
        .collect();
    json!({
        "alerts": alerts, "events": events, "invasions": invasions, "bounties": bounties,
        "nightwave": nightwave,
        "vendors": vendors::snapshot(payload, now, stock),
        "nightwaveSeason": {
            "number": payload["nightwave"]["season"].as_u64(),
            "affiliation": text(&payload["nightwave"]["tag"]),
            "start": time(&payload["nightwave"]["activation"]),
            "end": time(&payload["nightwave"]["expiry"]),
        },
        "resets": resets, "steel": steel, "circuitNormal": circuit,
        "weeklyRotations": weekly::project(payload, now),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_projection_keeps_the_game_transition_and_time_window() {
        let payload = json!({
            "duviriCycle": {"state":"Joy","nextState":"Anger",
                "activation":"2026-12-06T09:00:00Z","expiry":"2026-12-06T11:00:00Z"}
        });
        let start = world::parse_time("2026-12-06T09:00:00Z").unwrap();
        let end = world::parse_time("2026-12-06T11:00:00Z").unwrap();
        let state = world::parse(&payload, end - 1).unwrap();
        assert_eq!(
            cycle_row(&state.cycles[0], &payload),
            json!({"kind":"duviri","name":"Duviri","phase":"Joy","nextPhase":"Anger","start":start,"end":end}),
        );
        assert!(world::parse(&payload, end).unwrap().cycles.is_empty());
    }

    #[test]
    fn sacrifice_stock_excludes_only_consumed_recipe_copies_when_enabled() {
        let snapshot = json!({
            "Recipes": [
                {"ItemType": "/Blueprint", "ItemCount": 1},
                {"ItemType": "/Blueprint", "ItemCount": 3},
                {"ItemType": "/Reusable"},
                {"ItemType": "/Spent"}
            ],
            "MiscItems": [{"ItemType": "/Blueprint", "ItemCount": 2}],
            "SpecialItems": [{"ItemType": "/Equipment", "ItemCount": 9}, {"ItemType": "/Equipment"}],
            "PendingRecipes": [
                {"ItemType": "/Blueprint"}, {"ItemType": "/Blueprint"},
                {"ItemType": "/Reusable"}, {"ItemType": "/Spent"}, {"ItemType": "/Spent"}
            ]
        });
        let visible = sacrifice_stock(&snapshot, false, |_| false);
        let available = sacrifice_stock(&snapshot, true, |id| id == "/Reusable");
        assert_eq!(visible["/Blueprint"], 6);
        assert_eq!(available["/Blueprint"], 4);
        assert_eq!(available["/Reusable"], 1);
        assert_eq!(available["/Spent"], 0);
        assert_eq!(available["/Equipment"], 2);
    }

    #[test]
    fn syndicate_sacrifices_preserve_reusable_deimos_blueprints_without_a_cached_catalogue() {
        let arioli = "/Lotus/Types/Recipes/DeimosRecipes/Pets/InfestedPredatorMutagenCBlueprint";
        let zarim = "/Lotus/Types/Recipes/DeimosRecipes/Pets/InfestedCritterMutagenCBlueprint";
        let keratinos = "/Lotus/Types/Recipes/Weapons/WeaponParts/InfTransformClawsWeaponBladeBlueprint";
        let held = [arioli, zarim, keratinos].map(|id| json!({"ItemType": id}));
        let snapshot = json!({"Recipes": held, "PendingRecipes": held});
        let stock = sacrifice_stock(&snapshot, true, |id| syndicate_reusable_blueprint(None, id));
        assert_eq!((stock[arioli], stock[zarim], stock[keratinos]), (1, 1, 0));
    }


    #[test]
    fn activity_resets_use_live_windows_and_distinguish_the_two_archimedeas() {
        let now = world::parse_time("2026-12-06T10:00:00Z").unwrap();
        let payload = json!({
            "sortie": {"activation": "2026-12-05T17:00:00Z", "expiry": "2026-12-06T17:00:00Z",
                "boss": "Sargas Ruk", "variants": [{"node": "Rhea", "missionType": "Survival"}],
                "missions": [{"node": "Rhea", "mission": "Survival"}]},
            "archonHunt": {"expiry": "2026-12-06T10:00:00Z"},
            "archimedeas": [
                {"typeKey": "C T_ L A B", "activation": "2026-11-30T00:00:00Z",
                    "expiry": "2026-12-07T00:00:00Z", "missions": [{"missionType": "Extermination",
                        "faction": "Man in the Wall", "deviation": {"name": "Fissure Cascade"}}]},
                {"typeKey": "CT_HEX", "activation": "2026-12-07T00:00:00Z",
                    "expiry": "2026-12-14T00:00:00Z"}]
        });
        let result = activities(&payload, now, &baro::stock(None));
        let rows = result["resets"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["id"], "sortie");
        assert_eq!(rows[0]["boss"], "Sargas Ruk");
        assert_eq!(rows[0]["missions"].as_array().unwrap().len(), 1);
        assert_eq!(rows[1]["id"], "archimedeaLab");
        assert_eq!(rows[1]["missions"][0]["modifier"], "Fissure Cascade");

        let mut active_hunt = payload;
        active_hunt["archonHunt"] = json!({
            "activation":"2026-11-30T00:00:00Z", "expiry":"2026-12-07T00:00:00Z",
            "boss":"Archon Nira",
        });
        let result = activities(&active_hunt, now, &baro::stock(None));
        assert_eq!(result["resets"][1]["boss"], "Archon Nira");
        assert_eq!(result["resets"][1]["reward"], "Éclat d’Archonte ambre");
        assert!(result["resets"][0]["reward"].is_null());
        active_hunt["archonHunt"]["boss"] = json!("Boss inconnu");
        assert!(activities(&active_hunt, now, &baro::stock(None))["resets"][1]["reward"].is_null());
    }
    #[test]
    fn active_world_projection_keeps_reward_quantities_and_ignores_finished_activities() {
        let payload = json!({
            "alerts": [
                {"expiry":"2026-12-06T09:00:00Z","mission":{"node":"Earth","type":"Rescue"}},
                {"expiry":"unknown","mission":{"node":"Earth","type":"Rescue"}},
                {"id":"alert-venus", "activation":"2026-12-06T09:00:00Z",
                    "expiry":"2026-12-06T11:00:00Z","mission":{"node":"Venus","type":"Defense",
                    "minEnemyLevel":20,"maxEnemyLevel":30,
                    "reward":{"items":["Ferrite"],"countedItems":[{"type":"Ferrite","count":3}]}}}
            ],
            "invasions":[
                {"node":"Earth","completed":true},
                {"node":"Mars","completed":false,"completion":55.0,
                    "attacker":{"faction":"Corpus","factionKey":"Corpus","reward":{"credits":700}},
                    "defender":{"faction":"Grineer","factionKey":"Grineer"}}
            ],
            "syndicateMissions":[{"syndicate":"Ostrons","expiry":"2026-12-06T12:00:00Z",
                "jobs":[{"type":"Bounty","rewardPool":["Endo","Credits","Endo"]}]}],
            "steelPath":{"expiry":"2026-12-06T11:00:00Z","currentReward":{"name":"Forma","cost":75}}
        });
        let now = world::parse_time("2026-12-06T10:00:00Z").unwrap();
        let view = activities(&payload, now, &baro::stock(None));
        assert_eq!(view["alerts"].as_array().unwrap().len(), 1);
        assert_eq!(view["alerts"][0]["id"], "alert-venus");
        assert_eq!(view["alerts"][0]["start"], world::parse_time("2026-12-06T09:00:00Z").unwrap());
        assert_eq!(view["alerts"][0]["minLevel"], 20);
        assert_eq!(view["alerts"][0]["maxLevel"], 30);
        assert_eq!(view["alerts"][0]["rewards"], json!(["3 × Ferrite"]));
        assert_eq!(view["invasions"].as_array().unwrap().len(), 1);
        assert_eq!(view["invasions"][0]["attackerKey"], "Corpus");
        assert_eq!(view["invasions"][0]["defenderKey"], "Grineer");
        assert_eq!(view["invasions"][0]["progress"], 55.0);
        assert_eq!(
            view["invasions"][0]["attackRewards"],
            json!(["700 crédits"])
        );
        assert_eq!(
            view["bounties"][0]["jobs"][0]["rewards"],
            json!(["Credits", "Endo"])
        );
        assert_eq!(view["steel"]["cost"], 75);
    }
}

pub(crate) fn sacrifice_stock<'a>(
    snapshot: &'a Value,
    exclude_pending: bool,
    reusable: impl Fn(&str) -> bool,
) -> BTreeMap<&'a str, u64> {
    let mut stock = BTreeMap::<&str, u64>::new();
    let mut recipes = BTreeMap::<&str, u64>::new();
    for (name, counts) in [("MiscItems", &mut stock), ("Recipes", &mut recipes)] {
        for item in rows(&snapshot[name]) {
            if let Some(id) = text(&item["ItemType"]) {
                let quantity = match item.get("ItemCount") {
                    Some(value) => value.as_u64().unwrap_or_default(),
                    None => 1,
                };
                let count = counts.entry(id).or_default();
                *count = count.saturating_add(quantity);
            }
        }
    }
    if exclude_pending {
        for order in foundry::pending_orders(snapshot) {
            if let Some(count) = recipes.get_mut(order.blueprint.as_str()) {
                if !reusable(&order.blueprint) {
                    *count = count.saturating_sub(1);
                }
            }
        }
    }
    for (id, count) in recipes {
        let owned = stock.entry(id).or_default();
        *owned = owned.saturating_add(count);
    }
    for name in [
        "Suits", "LongGuns", "Pistols", "Melee", "Sentinels", "SentinelWeapons",
        "SpaceSuits", "SpaceGuns", "SpaceMelee", "OperatorAmps", "MechSuits",
        "Hoverboards", "MoaPets", "KubrowPets", "SpecialItems",
    ] {
        for item in rows(&snapshot[name]) {
            if let Some(id) = text(&item["ItemType"]) {
                let count = stock.entry(id).or_default();
                *count = count.saturating_add(1);
            }
        }
    }
    stock
}

pub(crate) fn syndicate_reusable_blueprint(
    book: Option<&wfhelper_rust::recipes::RecipeBook>,
    id: &str,
) -> bool {
    if let Some(recipe) = book.and_then(|book| book.get(id)) {
        return recipe.reusable;
    }
    // Both Deimos sacrifices have consumeOnUse=false in the Public Export's
    // ExportRecipes. Preserve them even before Foundry has cached the recipes.
    matches!(
        id,
        "/Lotus/Types/Recipes/DeimosRecipes/Pets/InfestedPredatorMutagenCBlueprint"
            | "/Lotus/Types/Recipes/DeimosRecipes/Pets/InfestedCritterMutagenCBlueprint"
    )
}

#[tauri::command]
pub async fn syndicate_snapshot(app: tauri::AppHandle, exclude_pending: Option<bool>, sacrifice_id: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let warning = refresh_inventory(&mut library).err();
        let exclude_pending = exclude_pending.unwrap_or(true);
        if exclude_pending || sacrifice_id.is_some() {
            let _ = crate::foundry_view::catalog(&mut library);
        }
        let inventory = &library.inventory;
        let source = source_time(inventory).ok_or("Inventaire local indisponible")?;
        let report = syndicates::report(inventory.snapshot())?;
        let stock = sacrifice_stock(inventory.snapshot(), exclude_pending, |id| {
            syndicate_reusable_blueprint(library.recipes.as_ref(), id)
        });
        let protection = sacrifice_id.as_deref().filter(|id| {
            warning.is_none() && report.rows.iter().flat_map(|row| &row.steps)
                .flat_map(|step| &step.items).any(|item| item.item_type == *id)
        }).and_then(|id| {
            crate::syndicate_recipe_protection::for_sacrifice(id, inventory, library.recipes.as_ref()?)
        });
        let rows: Vec<_> = report.rows.into_iter().map(|row| {
            let kind = match row.kind {
                syndicates::SyndicateKind::Normal => "Syndicats",
                syndicates::SyndicateKind::OpenWorld => "Mondes ouverts",
                syndicates::SyndicateKind::Other => "Autres",
            };
            let steps: Vec<_> = row.steps.iter().enumerate().map(|(index, step)| json!({
                "level": step.level, "title": step.title,
                "standing": (row.standing_known || index > 0).then_some(step.standing_needed),
                "credits": step.credits, "initiation": step.initiation,
                "items": step.items.iter().map(|item| {
                    let metadata = item_catalog::presentation(&item.item_type);
                    let fallback = item.item_type.rsplit('/').next().unwrap_or(&item.item_type);
                    json!({
                        "id": item.item_type, "name": if metadata.name == fallback { &item.name } else { metadata.name },
                        "count": item.count, "owned": stock.get(item.item_type.as_str()).copied().unwrap_or(0),
                        "image": metadata.image, "fallback_image": metadata.fallback_image,
                    })
                }).collect::<Vec<_>>(),
            })).collect();
            json!({
                "tag": row.tag, "name": row.name, "wikiPage": row.wiki_page,
                "kind": kind, "level": row.level_known.then_some(row.level), "title": row.title,
                "standing": row.standing_known.then_some(row.standing),
                "next": row.next_level, "remaining": row.standing_to_next,
                "daily": row.daily_remaining, "progress": row.progress_percent(),
                "dailyBin": row.daily_bin, "steps": steps, "opposed": row.opposed,
            })
        }).collect();
        Ok(json!({"source": source, "revision": inventory.revision(), "warning": warning, "cap": report.daily_cap, "credits": report.credits,
            "rows": rows, "relicStock": relic_source_stock(&inventory.rows), "sacrificeProtection": protection}))
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn relic_source_stock(rows: &[(String, String, u64)]) -> BTreeMap<String, [u64; 4]> {
    use wfhelper_rust::relics::{self, QUALITY_LABELS};

    let suffixes = [" Intact", " Exceptional", " Flawless", " Radiant"];
    let mut stock = BTreeMap::<String, [u64; 4]>::new();
    for (id, count) in relics::owned(rows) {
        let (_, refinement) = relics::variant(id);
        let Some(slot) = QUALITY_LABELS.iter().position(|label| *label == refinement) else { continue };
        let Some(name) = item_catalog::canonical_name(id).and_then(|name| name.strip_suffix(suffixes[slot])) else {
            continue;
        };
        let key = format!("{} relic", name.strip_suffix(" Relic").unwrap_or(name).to_ascii_lowercase());
        let counts = stock.entry(key).or_default();
        counts[slot] = counts[slot].saturating_add(count);
    }
    stock
}

#[cfg(test)]
#[test]
fn syndicate_sources_use_exact_catalog_names_and_keep_owned_refinements_separate() {
    let rows = [
        ("LevelKeys", "/Lotus/Types/Game/Projections/T1VoidProjectionABronze", 8),
        ("MiscItems", "/Lotus/Types/Game/Projections/T1VoidProjectionABronze", 3),
        ("MiscItems", "/Lotus/Types/Game/Projections/T1VoidProjectionAPlatinum", 2),
        ("MiscItems", "/Lotus/Types/Game/Projections/T1VoidProjectionHydroidPrimeBBronze", 4),
        ("MiscItems", "/Lotus/Types/Game/Projections/T1VoidProjectionNotInCatalogBronze", 9),
    ].map(|(kind, id, count)| (kind.to_owned(), id.to_owned(), count));
    let stock = relic_source_stock(&rows);
    assert_eq!(stock.len(), 2);
    assert_eq!(stock["lith s1 relic"], [8, 0, 0, 2]);
    assert_eq!(stock["lith b2 relic"], [4, 0, 0, 0]);
}
