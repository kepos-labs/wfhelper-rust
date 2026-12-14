use serde::Serialize;

#[path = "arbitration_archive.rs"]
pub(crate) mod archive;

const MAX_RUNS: usize = 1_000;
const REDUNDANT_SCREEN_MS: u64 = 30_000;
const SELECTION_MAX_AGE_MS: u64 = 120_000;
const START: &str = "Game [Info]: OnStateStarted, mission type=";
const SYNC: &str = "Sys [Info]: SyncAutoPopulatedConsumables for mission ";
const END: &str = "Sys [Info]: EOM missionLocationUnlocked=";
const DISRUPTION: &str =
    "Script [Info]: SentientArtifactMission.lua: Disruption: State change: ARTIFACT_ROUND";
const SELECTIONS: [&str; 4] = [
    "Script [Info]: MapRedux.lua: Confirm sector ",
    "Script [Info]: ThemedSquadOverlay.lua: Pending mission: ",
    "Script [Info]: ThemedSquadOverlay.lua: Lobby::Host_StartMatch: launching level for ",
    "Net [Info]: Set squad mission: {\"name\":\"",
];

fn node_id(raw: &str) -> Option<&str> {
    let digits = raw.strip_prefix("SolNode")?;
    ((1..=12).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(raw)
}

fn elite_node(event: &str) -> Option<Option<&str>> {
    SELECTIONS
        .into_iter()
        .find_map(|prefix| event.strip_prefix(prefix))
        .map(|rest| {
            let sector = rest.split(|c: char| c == '"' || c.is_whitespace()).next()?;
            node_id(sector.strip_suffix("_EliteAlert")?)
        })
}

fn mission_info(event: &str) -> Option<(&str, &str)> {
    let (kind, location) = event.strip_prefix(SYNC)?.split_once(" with location ")?;
    let node = node_id(location.split_whitespace().next()?)?;
    Some((kind, node))
}

#[derive(Debug, Serialize)]
struct Run<'a> {
    node: &'a str,
    kind: &'a str,
    start_ms: u64,
    end_ms: Option<u64>,
    status: &'static str,
    rotations: Option<Vec<u64>>,
    #[serde(skip)]
    round_open: bool,
    #[serde(skip)]
    journal_epoch: Option<i64>,
}

impl<'a> Run<'a> {
    fn new(node: &'a str, kind: &'a str, start_ms: u64, journal_epoch: Option<i64>) -> Self {
        Self {
            node,
            kind,
            start_ms,
            end_ms: None,
            status: "truncated",
            rotations: matches!(
                kind,
                "MT_SURVIVAL" | "MT_DEFENSE" | "MT_TERRITORY" | "MT_ARTIFACT"
            )
            .then(Vec::new),
            round_open: false,
            journal_epoch,
        }
    }

    fn observe(&mut self, time: u64, event: &str) {
        let Some(rotations) = &mut self.rotations else {
            return;
        };
        let screen = match self.kind {
            "MT_SURVIVAL" => "/Lotus/Interface/SurvivalReward.swf",
            "MT_DEFENSE" | "MT_TERRITORY" => "/Lotus/Interface/DefenseReward.swf",
            "MT_ARTIFACT" => {
                if event == DISRUPTION {
                    self.round_open = true;
                } else if event.strip_prefix(DISRUPTION) == Some("_DONE")
                    && std::mem::take(&mut self.round_open)
                {
                    rotations.push(time);
                }
                return;
            }
            _ => return,
        };
        if event.strip_prefix("Sys [Info]: Created ") == Some(screen)
            && rotations
                .last()
                .is_none_or(|last| time.saturating_sub(*last) > REDUNDANT_SCREEN_MS)
        {
            rotations.push(time);
        }
    }
}

fn parse(log: &[u8]) -> Result<Vec<Run<'_>>, String> {
    let mut runs = Vec::new();
    let mut selected = None;
    let mut confirmed = None;
    let mut active: Option<Run<'_>> = None;
    let mut high_water = 0;
    let mut journal_epoch = None;
    for line in log.split_inclusive(|&byte| byte == b'\n') {
        let Some(line) = line.strip_suffix(b"\n") else {
            break;
        };
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        let Some((stamp, event)) = line
            .trim_end_matches('\r')
            .trim_start_matches('\u{feff}')
            .split_once(' ')
        else {
            continue;
        };
        let Some(ms) = stamp
            .parse::<f64>()
            .ok()
            .filter(|value| (0.0..=604_800.0).contains(value))
            .map(|value| (value * 1_000.0).round() as u64)
        else {
            continue;
        };
        if ms.saturating_add(1000) < high_water || event.starts_with("Sys [Diag]: Current time:") {
            runs.extend(active.take());
            selected = None;
            confirmed = None;
            journal_epoch = if event.starts_with("Sys [Diag]: Current time:") {
                crate::mission_replay::utc_anchor(event, ms as f64 / 1000.0)
            } else {
                None
            };
        } else if ms < high_water {
            continue;
        }
        high_water = ms;

        if let Some(node) = elite_node(event) {
            selected = node.map(|node| (ms, node));
            confirmed = None;
        } else if let Some((kind, node)) = mission_info(event) {
            confirmed = selected
                .filter(|(when, expected)| node == *expected && ms - when <= SELECTION_MAX_AGE_MS)
                .map(|_| (ms, node, kind));
        } else if let Some(kind) = event
            .strip_prefix(START)
            .and_then(|kind| kind.split_whitespace().next())
        {
            let next = confirmed
                .take()
                .filter(|(when, _, expected)| kind == *expected && ms - when <= 10_000);
            selected = None;
            if !active.as_ref().is_some_and(|run| {
                run.kind == kind
                    && ms - run.start_ms <= 2_000
                    && next.is_none_or(|(_, node, _)| node == run.node)
            }) {
                runs.extend(active.take());
                if let Some((_, node, kind)) = next {
                    active = Some(Run::new(node, kind, ms, journal_epoch));
                }
            }
        } else if let Some(run) = active.as_mut() {
            if event
                .strip_prefix(END)
                .is_some_and(|end| matches!(end.trim(), "0" | "1"))
            {
                run.end_ms = Some(ms);
                run.status = "observed";
                runs.extend(active.take());
            } else if event.starts_with("Script [Info]: TopMenu.lua: Abort:")
                && !event.contains("Abort: in hub")
            {
                run.end_ms = Some(ms);
                run.status = "aborted";
                runs.extend(active.take());
            } else {
                run.observe(ms, event);
            }
        }
        if runs.len() + usize::from(active.is_some()) > MAX_RUNS {
            return Err("Le journal contient plus de 1 000 arbitrages.".into());
        }
    }
    runs.extend(active);
    Ok(runs)
}

#[tauri::command]
pub(crate) async fn replay_arbitration_log(
    window: tauri::WebviewWindow,
) -> Result<Option<serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(bytes) = crate::activity_log::choose_log(
            &window,
            "Choisir un journal pour rejouer les arbitrages",
        )?
        else {
            return Ok(None);
        };
        let rows = parse(&bytes)?;
        let offer = archive::stage(&rows)?;
        Ok(Some(serde_json::json!({"rows": rows, "offer": offer})))
    })
    .await
    .map_err(|_| "Rejeu des arbitrages interrompu.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_upstream_logs_match_arbitration_node_and_rotation_markers() {
        let fixtures: &[(&[u8], &str, Option<&[u64]>, &str)] = &[
            (
                include_bytes!("../../../tests/fixtures/arbi/mot-survival-ee.log"),
                "SolNode409",
                Some(&[735_449]),
                "observed",
            ),
            (
                include_bytes!("../../../tests/fixtures/arbi/rhea-interception-ee.log"),
                "SolNode18",
                Some(&[356_940]),
                "observed",
            ),
            (
                include_bytes!("../../../tests/fixtures/arbi/stoefler-defense-ee.log"),
                "SolNode305",
                Some(&[16_855_934, 16_936_816]),
                "observed",
            ),
            (
                include_bytes!("../../../tests/fixtures/arbi/oestrus-abort-ee.log"),
                "SolNode167",
                None,
                "aborted",
            ),
        ];
        for (log, node, rotations, status) in fixtures {
            let rows = parse(log).unwrap();
            assert_eq!(rows.len(), 1, "{node}: {rows:?}");
            assert_eq!(rows[0].node, *node);
            assert_eq!(rows[0].status, *status);
            assert_eq!(rows[0].rotations.as_deref(), *rotations);
        }
    }

    #[test]
    fn rejects_non_elite_and_stale_node_and_counts_only_actual_disruption_rounds() {
        let lines = format!(
            "1.000 {}SolNode1_EliteAlert\n2.000 {SYNC}MT_ARTIFACT with location SolNode2\n3.000 {START}MT_ARTIFACT\n4.000 {DISRUPTION}_DONE\n\
            10.000 {}SolNode2_EliteAlert\n11.000 {SYNC}MT_ARTIFACT with location SolNode2\n12.000 {START}MT_ARTIFACT\n\
            13.000 {DISRUPTION}_DONE\n14.000 {DISRUPTION}\n16.000 {DISRUPTION}_DONE\n17.000 {DISRUPTION}_DONE\n\
            18.000 Sys [Info]: Created /Lotus/Interface/SurvivalReward.swf\n19.000 {END}1",
            SELECTIONS[0], SELECTIONS[1]
        );
        let rows = parse(lines.as_bytes()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].node, "SolNode2");
        assert_eq!(rows[0].rotations.as_deref(), Some(&[16_000][..]));
        assert_eq!(rows[0].status, "truncated");
        assert!(parse(lines.replace("_EliteAlert", "").as_bytes())
            .unwrap()
            .is_empty());
    }
}
