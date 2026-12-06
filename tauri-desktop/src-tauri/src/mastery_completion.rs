use crate::{fetch_json, BROWSE_EXPORT};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

const MAX_INTRINSIC_RANK: u64 = 10;

pub(super) type Regions = BTreeMap<String, bool>;

#[derive(Serialize)]
struct Progress {
    done: Option<u64>,
    total: u64,
}

#[derive(Serialize, Default)]
pub(super) struct AccountCompletion {
    nodes: Option<Progress>,
    junctions: Option<Progress>,
    steel_nodes: Option<Progress>,
    steel_junctions: Option<Progress>,
    railjack: Option<Progress>,
    drifter: Option<Progress>,
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

pub(super) fn parse_regions(payload: &Value) -> Result<Regions, String> {
    let regions: Regions = payload
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(tag, node)| {
            let junction = node["missionType"] == "MT_JUNCTION";
            let grants_mastery = number(&node["masteryExp"]).is_some_and(|xp| xp > 0);
            (junction || grants_mastery).then(|| (tag.clone(), junction))
        })
        .collect();
    if regions.is_empty() {
        return Err("Le catalogue public ne contient aucun nœud de maîtrise.".into());
    }
    Ok(regions)
}

pub(super) fn catalog(load: bool) -> Result<Option<&'static Regions>, String> {
    static REGIONS: OnceLock<Regions> = OnceLock::new();
    if REGIONS.get().is_none() && load {
        let payload = fetch_json(&format!("{BROWSE_EXPORT}/ExportRegions.json"))?;
        let regions = parse_regions(&payload)?;
        return Ok(Some(REGIONS.get_or_init(|| regions)));
    }
    Ok(REGIONS.get())
}

pub(super) fn project(snapshot: &Value, regions: Option<&Regions>) -> AccountCompletion {
    let mut result = AccountCompletion::default();
    if let Some(regions) = regions {
        let missions = snapshot["Missions"].as_array();
        let mut completed = BTreeMap::new();
        for mission in missions.into_iter().flatten() {
            let Some(tag) = mission["Tag"].as_str() else {
                continue;
            };
            let steel = number(&mission["Tier"]).is_some_and(|tier| tier >= 1);
            if steel || number(&mission["Completes"]).is_some_and(|count| count > 0) {
                let entry = completed.entry(tag).or_insert(false);
                *entry |= steel;
            }
        }

        let progress = |junction: bool, steel: bool| {
            let mut total = 0;
            let mut done = 0;
            for (tag, &is_junction) in regions {
                if is_junction == junction {
                    total += 1;
                    if completed
                        .get(tag.as_str())
                        .is_some_and(|found| !steel || *found)
                    {
                        done += 1;
                    }
                }
            }
            Some(Progress {
                done: missions.map(|_| done),
                total,
            })
        };
        result.nodes = progress(false, false);
        result.junctions = progress(true, false);
        result.steel_nodes = progress(false, true);
        result.steel_junctions = progress(true, true);
    }

    if let Some(skills) = snapshot["PlayerSkills"].as_object() {
        let mut totals = [0, 0];
        let mut observed = [Some(0), Some(0)];
        for (key, value) in skills {
            if let Some(skill) = key.strip_prefix("LPS_") {
                let group = usize::from(skill.starts_with("DRIFT_"));
                totals[group] += MAX_INTRINSIC_RANK;
                observed[group] = observed[group]
                    .zip(number(value))
                    .map(|(sum, rank)| sum + rank.min(MAX_INTRINSIC_RANK));
            }
        }
        let progress = |group: usize| {
            (totals[group] > 0).then(|| Progress {
                done: observed[group],
                total: totals[group],
            })
        };
        result.railjack = progress(0);
        result.drifter = progress(1);
    }
    result
}
