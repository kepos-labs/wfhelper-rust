use crate::history_view::follow;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, Read};
use std::path::Path;
use std::sync::Mutex;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RUNS: usize = 10_000;
const START: &str = "Game [Info]: OnStateStarted, mission type=";
const COMMIT: &str = "Sys [Info]: EOM missionLocationUnlocked=";
const ABORT: &str = "TopMenu.lua: Abort:";
const ARCHIVE_MAX_BYTES: u64 = 2 * 1024 * 1024;
static ARCHIVE_WRITE: Mutex<()> = Mutex::new(());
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
    #[serde(skip)]
    started_at: Option<i64>,
    #[serde(skip)]
    journal_epoch: Option<i64>,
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

fn absolute_time(anchor: Option<i64>, uptime: f64) -> Option<i64> {
    anchor
        .filter(|_| uptime <= 604_800.0)
        .map(|utc| utc + (uptime * 1000.0).round() as i64)
}

fn valid_kind(kind: &str) -> bool {
    kind.starts_with("MT_")
        && (4..=42).contains(&kind.len())
        && kind.bytes().all(|c| c.is_ascii_uppercase() || c == b'_')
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
            if !valid_kind(kind) {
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
                    started_at: absolute_time(anchor, time),
                    journal_epoch: anchor,
                });
            }
        } else if event.starts_with(COMMIT) {
            if let Some(session) = pending.as_mut().filter(|session| time >= session.started) {
                session.ended_at = absolute_time(anchor, time);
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

// The UTC header and its uptime estimate the journal session's origin. Use it
// with the UTC start, end and type so copies deduplicate independently of path,
// while parallel game sessions with different origins remain distinct.
#[derive(Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ObservedMission {
    ended_at: i64,
    started_at: i64,
    journal_epoch: i64,
    kind: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    version: u32,
    missions: BTreeSet<ObservedMission>,
}

#[derive(Serialize)]
pub(crate) struct ArchiveImport {
    added: usize,
    duplicates: usize,
    undated: usize,
}

fn read_archive(path: &Path) -> Result<Archive, String> {
    let source = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Archive {
                version: 1,
                missions: BTreeSet::new(),
            });
        }
        Err(_) => return Err("Historique des missions indisponible.".into()),
    };
    let mut bytes = Vec::new();
    source
        .take(ARCHIVE_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Lecture de l’historique des missions impossible.")?;
    if bytes.len() as u64 > ARCHIVE_MAX_BYTES {
        return Err("Historique des missions trop volumineux.".into());
    }
    let archive: Archive =
        serde_json::from_slice(&bytes).map_err(|_| "Historique des missions invalide.")?;
    if archive.version != 1
        || archive.missions.len() > MAX_RUNS
        || archive.missions.iter().any(|mission| {
            !valid_kind(&mission.kind)
                || mission
                    .ended_at
                    .checked_sub(mission.started_at)
                    .is_none_or(|duration| !(0..=604_800_000).contains(&duration))
                || mission
                    .ended_at
                    .checked_sub(mission.journal_epoch)
                    .is_none_or(|uptime| !(0..=604_800_000).contains(&uptime))
                || mission.started_at < mission.journal_epoch
                || chrono::DateTime::from_timestamp_millis(mission.ended_at).is_none()
        })
    {
        return Err("Historique des missions invalide.".into());
    }
    Ok(archive)
}

fn archive_log(path: &Path, log: &[u8]) -> Result<ArchiveImport, String> {
    if log.len() as u64 > MAX_BYTES {
        return Err("Choisis un journal de 32 Mio au maximum.".into());
    }
    // A partially flushed final line cannot confirm a mission end.
    let complete = log
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(&[][..], |index| &log[..=index]);
    let rows = parse(complete)?;
    let _guard = ARCHIVE_WRITE
        .lock()
        .map_err(|_| "Historique temporairement indisponible.")?;
    let mut archive = read_archive(path)?;
    let mut report = ArchiveImport {
        added: 0,
        duplicates: 0,
        undated: 0,
    };
    for row in rows.into_iter().filter(|row| row.outcome == "committed") {
        let (Some(started_at), Some(ended_at), Some(journal_epoch)) =
            (row.started_at, row.ended_at, row.journal_epoch)
        else {
            report.undated += 1;
            continue;
        };
        let observed = ObservedMission {
            ended_at,
            started_at,
            journal_epoch,
            kind: row.kind,
        };
        if archive.missions.insert(observed) {
            report.added += 1;
        } else {
            report.duplicates += 1;
        }
    }
    if archive.missions.len() > MAX_RUNS {
        return Err("L’historique dépasserait 10 000 missions.".into());
    }
    if report.added > 0 {
        crate::history_view::inventory::write_json_atomically(path, &archive)
            .map_err(|_| "Enregistrement de l’historique des missions impossible.")?;
    }
    Ok(report)
}

fn archive_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|directory| directory.join("observed-missions.json"))
        .map_err(|_| "Dossier d’historique des missions indisponible.".into())
}

#[tauri::command]
pub(crate) async fn observed_missions(
    app: tauri::AppHandle,
) -> Result<Vec<ObservedMission>, String> {
    let path = archive_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        Ok(read_archive(&path)?.missions.into_iter().rev().collect())
    })
    .await
    .map_err(|_| "Lecture de l’historique interrompue.".to_owned())?
}

#[tauri::command]
pub(crate) async fn archive_mission_log(
    window: tauri::WebviewWindow,
) -> Result<Option<ArchiveImport>, String> {
    let archive = archive_path(window.app_handle())?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(picked) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Importer les fins de mission datées dans l’historique local")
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
        archive_log(&archive, &bytes).map(Some)
    })
    .await
    .map_err(|_| "Import de l’historique interrompu.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_reopening_deduplicates_a_copy_but_keeps_simultaneous_distinct_sessions() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("observed.json");
        let first = b"0.000 Sys [Diag]: Current time: Fri Jul 04 10:34:56 2026 [UTC: Fri Jul 04 10:34:56 2026]\n\
            2.000 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n\
            5.000 Sys [Info]: EOM missionLocationUnlocked=1\n";
        let other = b"0.000 Sys [Diag]: Current time: Fri Jul 04 10:34:55 2026 [UTC: Fri Jul 04 10:34:55 2026]\n\
            3.000 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n\
            6.000 Sys [Info]: EOM missionLocationUnlocked=1\n";
        assert_eq!(archive_log(&path, first).unwrap().added, 1);
        let copy = [first.as_slice(), b"6.000 Unrelated fixture data\n"].concat();
        assert_eq!(archive_log(&path, &copy).unwrap().duplicates, 1);
        assert_eq!(archive_log(&path, other).unwrap().added, 1);
        let loaded = read_archive(&path).unwrap();
        assert_eq!(loaded.missions.len(), 2);
        let mut rows = loaded.missions.iter();
        let (one, two) = (rows.next().unwrap(), rows.next().unwrap());
        assert_eq!(one.started_at, two.started_at);
        assert_eq!(one.ended_at, two.ended_at);
        assert_ne!(one.journal_epoch, two.journal_epoch);
    }

    #[test]
    fn archive_ignores_a_partial_final_line_and_will_not_rewrite_a_corrupt_store() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("observed.json");
        let undated = b"1.0 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n\
            2.0 Sys [Info]: EOM missionLocationUnlocked=1\n\
            3.0 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n\
            4.0 Sys [Info]: EOM missionLocationUnlocked=1";
        let report = archive_log(&path, undated).unwrap();
        assert_eq!((report.added, report.undated), (0, 1));
        assert!(!path.exists());
        std::fs::write(&path, br#"{"version":45,"missions":[]}"#).unwrap();
        let prior = std::fs::read(&path).unwrap();
        assert!(archive_log(&path, undated).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), prior);
    }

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
