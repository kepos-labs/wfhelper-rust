use serde::Serialize;
use std::fs::File;
use std::io::Read;
use tauri_plugin_dialog::DialogExt;

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RUNS: usize = 1_000;
const MAP: &str = "Script [Info]: EidolonMP.lua: Session map string: ";
const BOUNTY: &str = "/Lotus/Types/Gameplay/Venus/Jobs/Heists/HeistProfitTakerBountyFour";
const PHASE_PREFIX: &str = "Script [Info]: CamperHeistOrbFight.lua: Orb Fight - Starting ";
const PHASES: [&str; 4] = [
    "first attack Orb phase",
    "second attack Orb phase",
    "third attack Orb phase",
    "final attack Orb phase",
];
const END: &str = "Sys [Info]: EOM missionLocationUnlocked=";

#[derive(Debug, Serialize)]
struct Run {
    map_ms: u64,
    phase_marks_ms: [Option<u64>; 4],
    end_ms: Option<u64>,
    status: &'static str,
}

impl Run {
    fn new(map_ms: u64) -> Self {
        Self {
            map_ms,
            phase_marks_ms: [None; 4],
            end_ms: None,
            status: "truncated",
        }
    }

    fn finish(mut self, end_ms: u64) -> Self {
        self.end_ms = Some(end_ms);
        self.status = if self.phase_marks_ms.iter().all(Option::is_some) {
            "observed"
        } else {
            "missing_phases"
        };
        self
    }
}

fn parse(log: &[u8]) -> Result<Vec<Run>, String> {
    let mut runs = Vec::new();
    let mut active: Option<Run> = None;
    let mut high_water = 0;
    for complete_line in log.split_inclusive(|&byte| byte == b'\n') {
        let Some(line) = complete_line.strip_suffix(b"\n") else {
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
            high_water = ms;
        } else if ms < high_water {
            continue;
        } else {
            high_water = ms;
        }

        if let Some(map) = event.strip_prefix(MAP) {
            // Read only exact bounded asset tokens, never arbitrary content from the map.
            let observed = map
                .split(|c: char| !c.is_ascii_alphanumeric() && !"/_".contains(c))
                .any(|token| token == BOUNTY);
            if active
                .as_ref()
                .is_some_and(|run| !observed || run.phase_marks_ms.iter().any(Option::is_some))
            {
                runs.extend(active.take());
            }
            if observed && active.is_none() {
                active = Some(Run::new(ms));
            }
        } else if let Some(run) = active.as_mut() {
            if let Some(index) = event
                .strip_prefix(PHASE_PREFIX)
                .and_then(|phase| PHASES.iter().position(|&expected| phase == expected))
            {
                if run.phase_marks_ms[index].is_none()
                    && run.phase_marks_ms[index + 1..].iter().all(Option::is_none)
                {
                    run.phase_marks_ms[index] = Some(ms);
                }
            } else if event
                .strip_prefix(END)
                .is_some_and(|end| matches!(end.trim(), "0" | "1"))
            {
                if let Some(run) = active.take() {
                    runs.push(run.finish(ms));
                }
            } else if event.contains("TopMenu.lua: Abort:") && !event.contains("Abort: in hub") {
                run.status = "aborted";
                runs.extend(active.take());
            }
        }
        if runs.len() + usize::from(active.is_some()) > MAX_RUNS {
            return Err("Le journal contient plus de 1 000 parties Profit-Taker.".into());
        }
    }
    runs.extend(active);
    Ok(runs)
}

#[tauri::command]
pub(crate) async fn replay_profit_taker_log(
    window: tauri::WebviewWindow,
) -> Result<Option<serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choisir un journal pour rejouer Profit-Taker")
            .add_filter("Journaux", &["log", "txt"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = picked
            .into_path()
            .map_err(|_| "Journal local indisponible.")?;
        let file = File::open(path).map_err(|_| "Lecture du journal impossible.")?;
        let metadata = file
            .metadata()
            .map_err(|_| "Lecture du journal impossible.")?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES {
            return Err("Choisis un journal de 32 Mio au maximum.".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Lecture du journal impossible.")?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Choisis un journal de 32 Mio au maximum.".into());
        }
        Ok(Some(serde_json::json!({"rows": parse(&bytes)?})))
    })
    .await
    .map_err(|_| "Rejeu Profit-Taker interrompu.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const SINGLE: &[u8] = include_bytes!("../../../tests/fixtures/pt/host-single-run.log");
    const DOUBLE: &[u8] = include_bytes!("../../../tests/fixtures/pt/host-two-runs.log");

    #[test]
    fn stock_fixtures_have_exact_phase_marks_and_single_end_per_run() {
        let rows = parse(SINGLE).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].map_ms, 5_306_074);
        assert_eq!(
            rows[0].phase_marks_ms,
            [
                Some(5_327_733),
                Some(5_367_395),
                Some(5_377_123),
                Some(5_416_316)
            ]
        );
        assert_eq!(rows[0].end_ms, Some(5_487_335));
        assert_eq!(rows[0].status, "observed");
        let twice = parse(DOUBLE).unwrap();
        assert_eq!(twice.len(), 2);
        assert_eq!(twice[1].phase_marks_ms[2], Some(5_767_925));
        assert_eq!(twice[1].end_ms, Some(5_852_861));
    }

    #[test]
    fn partial_tail_wrong_bounty_and_restart_do_not_create_a_completed_run() {
        let head = format!("1.000 {MAP}{BOUNTY}\n2.000 {PHASE_PREFIX}{}\n", PHASES[0]);
        let partial = format!("{head}3.000 {END}1");
        let first = &parse(partial.as_bytes()).unwrap()[0];
        assert_eq!(first.status, "truncated");
        assert_eq!(first.end_ms, None);
        let reset = format!("{head}0.000 Sys [Diag]: Current time: reset\n3.000 {END}1\n");
        assert_eq!(parse(reset.as_bytes()).unwrap()[0].status, "truncated");
        let other = head.replace(BOUNTY, &format!("{BOUNTY}Extra"));
        assert!(parse(other.as_bytes()).unwrap().is_empty());
        let missing = format!("{head}3.000 {END}1\n");
        assert_eq!(
            parse(missing.as_bytes()).unwrap()[0].status,
            "missing_phases"
        );
        let reversed = format!(
            "{head}3.000 {PHASE_PREFIX}{}\n4.000 {PHASE_PREFIX}{}\n5.000 {END}1\n",
            PHASES[2], PHASES[1]
        );
        assert_eq!(
            parse(reversed.as_bytes()).unwrap()[0].phase_marks_ms,
            [Some(2000), None, Some(3000), None]
        );
    }
}
