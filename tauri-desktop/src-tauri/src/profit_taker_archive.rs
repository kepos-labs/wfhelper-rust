use super::Run;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Manager;

const MAX_ROWS: usize = 10_000;
const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_MILLIS: u64 = 604_800_000;
const LOCK_ERROR: &str = "Archive Profit-Taker temporairement indisponible.";

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
struct Key {
    ended_at: i64,
    map_at: i64,
    journal_epoch: i64,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    key: Key,
    marks_ms: [u64; 4],
}

impl Record {
    fn from_run(run: &Run) -> Option<Self> {
        if run.status != "observed" {
            return None;
        }
        let epoch = run.journal_epoch?;
        let [Some(a), Some(b), Some(c), Some(d)] = run.phase_marks_ms else {
            return None;
        };
        let row = Self {
            key: Key {
                ended_at: epoch + run.end_ms? as i64,
                map_at: epoch + run.map_ms as i64,
                journal_epoch: epoch,
            },
            marks_ms: [a, b, c, d],
        };
        row.valid().then_some(row)
    }

    fn valid(&self) -> bool {
        let key = self.key;
        let relative = |value: i64| {
            value
                .checked_sub(key.journal_epoch)
                .and_then(|offset| u64::try_from(offset).ok())
        };
        relative(key.ended_at).is_some_and(|end| end <= MAX_MILLIS && self.marks_ms[3] <= end)
            && relative(key.map_at).is_some_and(|map| map <= self.marks_ms[0])
            && self.marks_ms.windows(2).all(|pair| pair[0] < pair[1])
            && chrono::DateTime::from_timestamp_millis(key.ended_at).is_some()
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    version: u8,
    rows: Vec<Record>,
}

#[derive(Serialize)]
pub(super) struct Offer {
    token: u32,
    eligible: usize,
}

#[derive(Serialize)]
pub(crate) struct ImportReport {
    added: usize,
    duplicates: usize,
    conflicts: usize,
    rows: Vec<Record>,
}

struct Staged {
    token: u32,
    rows: Vec<Record>,
}
static PENDING: Mutex<(u32, Option<Staged>)> = Mutex::new((0, None));
static WRITE: Mutex<()> = Mutex::new(());

pub(super) fn stage(rows: &[Run]) -> Result<Option<Offer>, String> {
    let mut pending = PENDING.lock().map_err(|_| LOCK_ERROR)?;
    pending.1 = None;
    let rows = rows.iter().filter_map(Record::from_run).collect::<Vec<_>>();
    let eligible = rows.len();
    if eligible == 0 {
        return Ok(None);
    }
    pending.0 = pending.0.wrapping_add(1);
    let token = pending.0;
    pending.1 = Some(Staged { token, rows });
    Ok(Some(Offer { token, eligible }))
}

fn read(path: &Path) -> Result<Archive, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Archive {
                version: 1,
                rows: Vec::new(),
            })
        }
        Err(_) => return Err("Lecture de l’archive Profit-Taker impossible.".into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Lecture de l’archive Profit-Taker impossible.")?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("Archive Profit-Taker trop volumineuse.".into());
    }
    let archive: Archive =
        serde_json::from_slice(&bytes).map_err(|_| "Archive Profit-Taker invalide.")?;
    let unique = archive
        .rows
        .iter()
        .map(|row| row.key)
        .collect::<std::collections::BTreeSet<_>>();
    if archive.version != 1
        || archive.rows.len() > MAX_ROWS
        || unique.len() != archive.rows.len()
        || !archive.rows.iter().all(Record::valid)
    {
        return Err("Archive Profit-Taker invalide.".into());
    }
    Ok(archive)
}

fn save(path: &Path, rows: &[Record]) -> Result<ImportReport, String> {
    let _guard = WRITE.lock().map_err(|_| LOCK_ERROR)?;
    let mut archive = read(path)?;
    let mut all = archive
        .rows
        .into_iter()
        .map(|row| (row.key, row))
        .collect::<BTreeMap<_, _>>();
    let mut report = ImportReport {
        added: 0,
        duplicates: 0,
        conflicts: 0,
        rows: Vec::new(),
    };
    for &row in rows {
        if let Some(old) = all.get(&row.key) {
            if old.marks_ms == row.marks_ms {
                report.duplicates += 1;
            } else {
                report.conflicts += 1;
            }
        } else {
            all.insert(row.key, row);
            report.added += 1;
        }
    }
    archive.rows = all.into_values().rev().collect();
    if report.added > 0 {
        if archive.rows.len() > MAX_ROWS
            || serde_json::to_vec(&archive).map_or(true, |archive| archive.len() as u64 > MAX_FILE)
        {
            return Err("Archive Profit-Taker trop volumineuse.".into());
        }
        crate::history_view::inventory::write_json_atomically(path, &archive)
            .map_err(|_| "Écriture de l’archive Profit-Taker impossible.")?;
    }
    report.rows = archive.rows;
    Ok(report)
}

fn path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|root| root.join("observed-profit-taker.json"))
        .map_err(|_| "Dossier de l’archive Profit-Taker indisponible.".into())
}

#[tauri::command]
pub(crate) async fn saved_profit_taker_replays(
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    let path = path(&app)?;
    tauri::async_runtime::spawn_blocking(move || Ok(serde_json::json!({"rows": read(&path)?.rows})))
        .await
        .map_err(|_| LOCK_ERROR.to_owned())?
}

fn confirm(path: &Path, token: u32) -> Result<ImportReport, String> {
    let mut pending = PENDING.lock().map_err(|_| LOCK_ERROR)?;
    let staged = pending
        .1
        .as_ref()
        .filter(|batch| batch.token == token)
        .ok_or("Cet aperçu n’est plus disponible. Relis le journal.")?;
    let report = save(path, &staged.rows)?;
    pending.1 = None;
    Ok(report)
}

#[tauri::command]
pub(crate) async fn archive_profit_taker_replay(
    app: tauri::AppHandle,
    token: u32,
) -> Result<ImportReport, String> {
    let path = path(&app)?;
    tauri::async_runtime::spawn_blocking(move || confirm(&path, token))
        .await
        .map_err(|_| LOCK_ERROR.to_owned())?
}

#[tauri::command]
pub(crate) fn discard_profit_taker_replay(token: u32) -> Result<(), String> {
    let mut pending = PENDING.lock().map_err(|_| LOCK_ERROR)?;
    if pending.1.as_ref().is_some_and(|batch| batch.token == token) {
        pending.1 = None;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn exact_fixture_replay_archives_only_after_confirmation_once_and_reopens() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("archive.json");
        let fixture = include_bytes!("../../../tests/fixtures/pt/host-two-runs.log");
        let runs = super::super::parse(fixture).unwrap();
        let offer = stage(&runs).unwrap().unwrap();
        assert_eq!(offer.eligible, 2);
        assert!(confirm(&path, offer.token.wrapping_add(10)).is_err());
        assert!(!path.exists());
        discard_profit_taker_replay(offer.token).unwrap();
        assert!(confirm(&path, offer.token).is_err());
        assert!(!path.exists());

        let token = stage(&runs).unwrap().unwrap().token;
        assert_eq!(confirm(&path, token).unwrap().added, 2);
        assert!(confirm(&path, token).is_err());
        let copy = [fixture.as_slice(), b"6000.0 synthetic tail\n"].concat();
        let copied = super::super::parse(&copy).unwrap();
        let token = stage(&copied).unwrap().unwrap().token;
        let report = confirm(&path, token).unwrap();
        assert_eq!((report.added, report.duplicates), (0, 2));
        let stored = read(&path).unwrap().rows;
        assert_eq!(stored[1].marks_ms[1] - stored[1].marks_ms[0], 39_662);
        let mut disputed = stored[1];
        disputed.marks_ms[1] += 5;
        assert_eq!(save(&path, &[disputed]).unwrap().conflicts, 1);
        assert_eq!(read(&path).unwrap().rows[1].marks_ms, stored[1].marks_ms);
        fs::write(&path, b"{invalid").unwrap();
        assert!(save(&path, &stored).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{invalid");
    }

    #[test]
    fn archived_records_require_anchor_and_four_ordered_markers_and_end() {
        let mut run = Run::new(1_000, Some(1_000_000));
        run.phase_marks_ms = [Some(2_000), Some(3_000), Some(4_000), Some(5_000)];
        assert!(Record::from_run(&run).is_none());
        let mut run = run.finish(6_000);
        assert!(Record::from_run(&run).is_some());
        run.phase_marks_ms[2] = None;
        assert!(Record::from_run(&run).is_none());
        run.phase_marks_ms[2] = Some(2_000);
        assert!(Record::from_run(&run).is_none());
        run.phase_marks_ms[2] = Some(4_000);
        run.journal_epoch = None;
        assert!(Record::from_run(&run).is_none());
    }
}
