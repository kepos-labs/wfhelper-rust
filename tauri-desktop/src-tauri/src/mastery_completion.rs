use crate::{fetch_json, BROWSE_EXPORT};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

const MAX_INTRINSIC_RANK: u64 = 10;
const INTRINSIC_MASTERY_XP: u64 = 1_500;
const JUNCTION_MASTERY_XP: u64 = 1_000;

pub(super) struct Region {
    junction: bool,
    xp: u64,
}

pub(super) type Regions = BTreeMap<String, Region>;

#[derive(Default)]
struct CompletedRegion {
    normal_cleared: bool,
    steel_cleared: bool,
    steel_mastery_evidence: bool,
}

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
    #[serde(skip)]
    pub(super) observed_xp: u64,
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
            let xp = if junction {
                JUNCTION_MASTERY_XP
            } else {
                number(&node["masteryExp"]).unwrap_or(0)
            };
            (xp > 0).then(|| (tag.clone(), Region { junction, xp }))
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
        let mut completed = BTreeMap::<_, CompletedRegion>::new();
        for mission in missions.into_iter().flatten() {
            let Some(tag) = mission["Tag"].as_str() else {
                continue;
            };
            let tier = number(&mission["Tier"]).unwrap_or(0);
            let normal = number(&mission["Completes"]).is_some_and(|count| count > 0);
            if normal || tier > 0 {
                let entry = completed.entry(tag).or_default();
                entry.normal_cleared |= normal;
                entry.steel_cleared |= tier >= 1;
                entry.steel_mastery_evidence |= tier == 1;
            }
        }
        for (tag, completion) in &completed {
            if let Some(region) = regions.get(*tag) {
                let normal = completion.normal_cleared;
                let steel = completion.steel_mastery_evidence;
                let xp = region.xp.saturating_mul(u64::from(normal || steel) + u64::from(steel));
                result.observed_xp = result.observed_xp.saturating_add(xp);
            }
        }

        let progress = |junction: bool, steel: bool| {
            let mut total = 0;
            let mut done = 0;
            for (tag, region) in regions {
                if region.junction == junction {
                    total += 1;
                    if completed
                        .get(tag.as_str())
                        .is_some_and(|completion| !steel || completion.steel_cleared)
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
                let rank = number(value).map(|rank| rank.min(MAX_INTRINSIC_RANK));
                if let Some(rank) = rank {
                    result.observed_xp = result.observed_xp.saturating_add(rank * INTRINSIC_MASTERY_XP);
                }
                observed[group] = observed[group]
                    .zip(rank)
                    .map(|(sum, rank)| sum + rank);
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
