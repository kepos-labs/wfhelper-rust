use crate::history_view::follow;
use serde::Serialize;
use std::io::BufRead;
use std::sync::Mutex;
use tauri_plugin_dialog::DialogExt;

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RUNS: usize = 10_000;
const START: &str = "Game [Info]: OnStateStarted, mission type=";
const COMMIT: &str = "Sys [Info]: EOM missionLocationUnlocked=";
const ABORT: &str = "TopMenu.lua: Abort:";
static LOG_FOLLOW: Mutex<follow::Follow> = Mutex::new(follow::Follow::new());

fn parse_followed(content: &str) -> Result<serde_json::Value, String> {
    // Drop an unflushed line so a partial EOM marker cannot terminate a segment.
    let complete = content.rsplit_once('\n').map_or("", |(lines, _)| lines);
    let rows = parse(complete.as_bytes())?;
    Ok(serde_json::json!({"rows": rows}))
}

#[tauri::command]
pub(crate) async fn choose_mission_log(
    window: tauri::WebviewWindow,
) -> Result<Option<serde_json::Value>, String> {
    follow::choose_file(
        window,
        &LOG_FOLLOW,
        "Choisir le journal Warframe à suivre",
        "Journaux",
        &["log", "txt"],
        parse_followed,
    )
    .await
}

#[tauri::command]
pub(crate) async fn poll_mission_log(
    seen: Option<u32>,
) -> Result<Option<serde_json::Value>, String> {
    follow::poll(&LOG_FOLLOW, seen, parse_followed).await
}

#[tauri::command]
pub(crate) fn stop_mission_log() -> Result<(), String> {
    follow::stop(&LOG_FOLLOW)
}

#[derive(Serialize)]
struct Session {
    kind: String,
    started: f64,
    ended: Option<f64>,
    outcome: &'static str,
    ended_at: Option<i64>,
}

fn utc_anchor(event: &str, uptime: f64) -> Option<i64> {
    let (_, stamp) = event.split_once("[UTC: ")?;
    let mut fields = stamp.strip_suffix(']')?.split_whitespace();
    fields.next()?; // Weekday
    let month_name = fields.next()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|&month| month == month_name)?
        + 1;
    let day = fields.next()?.parse::<u8>().ok()?;
    let clock = fields.next()?;
    let year = fields.next()?.parse::<u16>().ok()?;
    if fields.next().is_some() || uptime > 604_800.0 {
        return None;
    }
    let iso = format!("{year:04}-{month:02}-{day:02}T{clock}Z");
    wfhelper_rust::foundry::iso_timestamp_ms(&iso).map(|utc| utc - (uptime * 1000.0).round() as i64)
}

fn record(
    rows: &mut Vec<Session>,
    pending: &mut Option<Session>,
    end: Option<f64>,
    outcome: &'static str,
) -> Result<(), String> {
    if let Some(mut session) = pending.take() {
        if rows.len() == MAX_RUNS {
            return Err("Le journal contient plus de 10 000 segments de mission.".into());
        }
        session.ended = end;
        session.outcome = outcome;
        rows.push(session);
    }
    Ok(())
}

fn parse<R: BufRead>(reader: R) -> Result<Vec<Session>, String> {
    let mut rows = Vec::new();
    let mut pending = None;
    let mut last_time = 0.0_f64;
    let mut anchor = None;
    for line in reader.split(b'\n') {
        let line = line.map_err(|error| error.to_string())?;
        let Ok(line) = std::str::from_utf8(&line) else {
            continue;
        };
        let Some((stamp, event)) = line
            .trim_end_matches('\r')
            .trim_start_matches('\u{feff}')
            .split_once(' ')
        else {
            continue;
        };
        let Ok(time) = stamp.parse::<f64>() else {
            continue;
        };
        if !time.is_finite() || time < 0.0 {
            continue;
        }
        if time + 1.0 < last_time || event.starts_with("Sys [Diag]: Current time:") {
            record(&mut rows, &mut pending, None, "reset")?;
            last_time = time;
            anchor = if event.starts_with("Sys [Diag]: Current time:") {
                utc_anchor(event, time)
            } else {
                None
            };
        } else {
            last_time = last_time.max(time);
        }
        if let Some(kind) = event.strip_prefix(START) {
            let Some(kind) = kind.split_whitespace().next() else {
                continue;
            };
            if !kind.starts_with("MT_")
                || kind.len() > 42
                || !kind.bytes().all(|c| c.is_ascii_uppercase() || c == b'_')
            {
                continue;
            }
            if pending.as_ref().is_some_and(|session: &Session| {
                session.kind == kind && time - session.started <= 2.0
            }) {
                continue;
            }
            record(&mut rows, &mut pending, None, "interrupted")?;
            if !matches!(kind, "MT_HUB" | "MT_PVP") {
                pending = Some(Session {
                    kind: kind.into(),
                    started: time,
                    ended: None,
                    outcome: "open",
                    ended_at: None,
                });
            }
        } else if event.starts_with(COMMIT) {
            if let Some(session) = pending.as_mut().filter(|session| time >= session.started) {
                session.ended_at = anchor
                    .filter(|_| time <= 604_800.0)
                    .map(|utc| utc + (time * 1000.0).round() as i64);
                record(&mut rows, &mut pending, Some(time), "committed")?;
            }
        } else if event.contains(ABORT) && !event.contains("Abort: in hub") {
            if pending
                .as_ref()
                .is_some_and(|session| time >= session.started)
            {
                record(&mut rows, &mut pending, Some(time), "aborted")?;
            }
        }
    }
    record(&mut rows, &mut pending, None, "open")?;
    Ok(rows)
}

#[tauri::command]
pub(crate) async fn replay_mission_log(
    window: tauri::WebviewWindow,
) -> Result<Option<serde_json::Value>, String> {
    use std::{
        fs::File,
        io::{BufReader, Read},
    };
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = window.dialog().file().set_parent(&window)
            .set_title("Choisir un journal Warframe").add_filter("Journaux", &["log", "txt"])
            .blocking_pick_file() else { return Ok(None); };
        let path = picked.into_path().map_err(|error| error.to_string())?;
        let file = File::open(&path).map_err(|error| error.to_string())?;
        let meta = file.metadata().map_err(|error| error.to_string())?;
        if !meta.is_file() || meta.len() > MAX_BYTES {
            return Err("Choisis un journal de 32 Mio au maximum.".into());
        }
        let rows = parse(BufReader::new(file.take(meta.len())))?;
        Ok(Some(serde_json::json!({"filename": path.file_name().unwrap_or_default().to_string_lossy(), "rows": rows})))
    }).await.map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_anchors_commit_to_explicit_utc_and_drops_stale_anchor_on_restart() {
        let log = b"0.234 Sys [Diag]: Current time: Fri Jul 04 12:34:56 2026 [UTC: Fri Jul 04 10:34:56 2026]\r\n\
            1.000 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n\
            5.234 Sys [Info]: EOM missionLocationUnlocked=1\n\
            0.000 Sys [Diag]: Current time: stamp without time zone\n\
            1.000 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n\
            2.000 Sys [Info]: EOM missionLocationUnlocked=1\n";
        let rows = parse(&log[..]).unwrap();
        assert_eq!(
            rows[0].ended_at,
            wfhelper_rust::foundry::iso_timestamp_ms("2026-07-04T10:35:01Z")
        );
        assert_eq!(rows[1].ended_at, None);
    }

    #[test]
    fn following_only_processes_newline_terminated_markers() {
        let start = "3.000 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n";
        let commit = "12.000 Sys [Info]: EOM missionLocationUnlocked=1";
        let partial = parse_followed(&format!("{start}{commit}")).unwrap();
        assert_eq!(partial["rows"][0]["outcome"], "open");
        let complete = parse_followed(&format!("{start}{commit}\n")).unwrap();
        assert_eq!(complete["rows"][0]["outcome"], "committed");
    }

    #[test]
    fn replay_ignores_initialization_and_duplicates_and_preserves_a_reset() {
        let log = b"4.010 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n\
            4.500 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n\
            10.950 Sys [Info]: Created /Lotus/Interface/EndOfMatch.swf\n\
            15.000 Sys [Info]: EOM missionLocationUnlocked=1\n\
            15.001 Sys [Info]: EOM missionLocationUnlocked=1\n\
            16.000 Game [Info]: OnStateStarted, mission type=MT_DEFENSE\n\
            0.234 Sys [Diag]: Current time: synthetic\n\
            1.000 Game [Info]: OnStateStarted, mission type=MT_SURVIVAL\n\
            6.000 Script [Info]: TopMenu.lua: Abort: fixture\n\
            7.000 Game [Info]: OnStateStarted, mission type=MT_RESCUE\n";
        let rows = parse(&log[..]).unwrap();
        assert_eq!(
            rows.iter().map(|row| row.outcome).collect::<Vec<_>>(),
            ["committed", "reset", "aborted", "open"]
        );
        assert_eq!(rows[0].started, 4.01);
        assert_eq!(rows[0].ended, Some(15.0));
        assert_eq!(rows[1].ended, None);
        assert_eq!(rows[2].ended, Some(6.0));
    }
}
