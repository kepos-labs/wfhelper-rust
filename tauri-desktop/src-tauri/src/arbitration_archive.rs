use super::{node_id, Run};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Manager;

const MAX_ROWS: usize = 10_000;
const MAX_ROTATIONS: usize = 4_096;
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_MILLIS: u64 = 604_800_000;
const LOCK_ERROR: &str = "Archive des arbitrages temporairement indisponible.";

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
struct Key {
    ended_at: i64,
    started_at: i64,
    journal_epoch: i64,
    node: String,
    kind: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    key: Key,
    offsets_ms: Vec<u64>,
}

impl Record {
    fn from_run(run: &Run<'_>) -> Option<Self> {
        if run.status != "observed" {
            return None;
        }
        let epoch = run.journal_epoch?;
        let end = run.end_ms?;
        let offsets_ms = run
            .rotations
            .as_ref()?
            .iter()
            .map(|&rotation| rotation.checked_sub(run.start_ms))
            .collect::<Option<Vec<_>>>()?;
        let key = Key {
            ended_at: epoch + end as i64,
            started_at: epoch + run.start_ms as i64,
            journal_epoch: epoch,
            node: run.node.to_owned(),
            kind: run.kind.to_owned(),
        };
        let row = Self { key, offsets_ms };
        row.valid().then_some(row)
    }

    fn valid(&self) -> bool {
        let key = &self.key;
        let duration = key
            .ended_at
            .checked_sub(key.started_at)
            .and_then(|value| u64::try_from(value).ok());
        node_id(&key.node).is_some()
            && matches!(
                key.kind.as_str(),
                "MT_SURVIVAL" | "MT_DEFENSE" | "MT_TERRITORY" | "MT_ARTIFACT"
            )
            && key.started_at >= key.journal_epoch
            && key
                .ended_at
                .checked_sub(key.journal_epoch)
                .is_some_and(|offset| (0..=MAX_MILLIS as i64).contains(&offset))
            && chrono::DateTime::from_timestamp_millis(key.ended_at).is_some()
            && (1..=MAX_ROTATIONS).contains(&self.offsets_ms.len())
            && self.offsets_ms.windows(2).all(|pair| pair[0] < pair[1])
            && duration
                .is_some_and(|value| self.offsets_ms.last().is_some_and(|&last| last <= value))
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

pub(super) fn stage(rows: &[Run<'_>]) -> Result<Option<Offer>, String> {
    let mut pending = PENDING.lock().map_err(|_| LOCK_ERROR)?;
    let records = rows.iter().filter_map(Record::from_run).collect::<Vec<_>>();
    pending.1 = None;
    if records.is_empty() {
        return Ok(None);
    }
    pending.0 = pending.0.wrapping_add(1);
    let token = pending.0;
    let eligible = records.len();
    pending.1 = Some(Staged {
        token,
        rows: records,
    });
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
        Err(_) => return Err("Lecture de l’archive des arbitrages impossible.".into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Lecture de l’archive des arbitrages impossible.")?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("Archive des arbitrages trop volumineuse.".into());
    }
    let archive: Archive =
        serde_json::from_slice(&bytes).map_err(|_| "Archive des arbitrages invalide.")?;
    let unique = archive
        .rows
        .iter()
        .map(|row| &row.key)
        .collect::<std::collections::BTreeSet<_>>();
    if archive.version != 1
        || archive.rows.len() > MAX_ROWS
        || unique.len() != archive.rows.len()
        || !archive.rows.iter().all(Record::valid)
    {
        return Err("Archive des arbitrages invalide.".into());
    }
    Ok(archive)
}

fn save(path: &Path, rows: &[Record]) -> Result<ImportReport, String> {
    let _guard = WRITE.lock().map_err(|_| LOCK_ERROR)?;
    let mut archive = read(path)?;
    let mut all = archive
        .rows
        .into_iter()
        .map(|row| (row.key.clone(), row))
        .collect::<BTreeMap<_, _>>();
    let mut report = ImportReport {
        added: 0,
        duplicates: 0,
        conflicts: 0,
        rows: Vec::new(),
    };
    for row in rows {
        if let Some(old) = all.get(&row.key) {
            if old.offsets_ms == row.offsets_ms {
                report.duplicates += 1;
            } else {
                report.conflicts += 1;
            }
        } else {
            all.insert(row.key.clone(), row.clone());
            report.added += 1;
        }
    }
    archive.rows = all.into_values().rev().collect();
    if report.added > 0 {
        if archive.rows.len() > MAX_ROWS
            || serde_json::to_vec(&archive).map_or(true, |archive| archive.len() as u64 > MAX_FILE)
        {
            return Err("Archive des arbitrages trop volumineuse.".into());
        }
        crate::history_view::inventory::write_json_atomically(path, &archive)
            .map_err(|_| "Écriture de l’archive des arbitrages impossible.")?;
    }
    report.rows = archive.rows;
    Ok(report)
}

fn path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|root| root.join("observed-arbitrations.json"))
        .map_err(|_| "Dossier de l’archive des arbitrages indisponible.".into())
}

#[tauri::command]
pub(crate) async fn saved_arbitration_replays(
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    let path = path(&app)?;
    tauri::async_runtime::spawn_blocking(move || Ok(serde_json::json!({"rows": read(&path)?.rows})))
        .await
        .map_err(|_| LOCK_ERROR.to_owned())?
}

#[tauri::command]
pub(crate) async fn archive_arbitration_replay(
    app: tauri::AppHandle,
    token: u32,
) -> Result<ImportReport, String> {
    let path = path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut pending = PENDING.lock().map_err(|_| LOCK_ERROR)?;
        let staged = pending
            .1
            .as_ref()
            .filter(|batch| batch.token == token)
            .ok_or("Cet aperçu n’est plus disponible. Relis le journal.")?;
        let report = save(&path, &staged.rows)?;
        pending.1 = None;
        Ok(report)
    })
    .await
    .map_err(|_| LOCK_ERROR.to_owned())?
}

#[tauri::command]
pub(crate) fn discard_arbitration_replay(token: u32) -> Result<(), String> {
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
    fn replay_archive_is_explicit_stable_across_copies_and_preserves_prior_rotations() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("archive.json");
        let fixture = include_bytes!("../../../tests/fixtures/arbi/rhea-interception-ee.log");
        let replay = super::super::parse(fixture).unwrap();
        assert_eq!(stage(&replay).unwrap().unwrap().eligible, 1);
        assert!(!path.exists());
        let rows = replay
            .iter()
            .filter_map(Record::from_run)
            .collect::<Vec<_>>();
        let accepted = save(&path, &rows).unwrap();
        assert_eq!((accepted.added, accepted.duplicates), (1, 0));
        let copy = [fixture.as_slice(), b"360.0 unrelated synthetic tail\n"].concat();
        let replay = super::super::parse(&copy).unwrap();
        let copies = replay
            .iter()
            .filter_map(Record::from_run)
            .collect::<Vec<_>>();
        assert_eq!(save(&path, &copies).unwrap().duplicates, 1);
        let mut dispute = copies;
        dispute[0].offsets_ms[0] += 100;
        assert_eq!(save(&path, &dispute).unwrap().conflicts, 1);
        assert_eq!(read(&path).unwrap().rows[0].offsets_ms, vec![253_700]);
        let raw = fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("_EliteAlert"));
        fs::write(&path, b"{invalid").unwrap();
        assert!(save(&path, &rows).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{invalid");
    }

    #[test]
    fn archive_refuses_aborted_unanchored_or_rotationless_runs() {
        let mut run = Run::new("SolNode18", "MT_TERRITORY", 1_000, Some(1_000_000));
        run.status = "observed";
        run.end_ms = Some(3_000);
        assert!(Record::from_run(&run).is_none());
        run.rotations = Some(vec![2_000]);
        assert!(Record::from_run(&run).is_some());
        run.status = "aborted";
        assert!(Record::from_run(&run).is_none());
        run.status = "observed";
        run.journal_epoch = None;
        assert!(Record::from_run(&run).is_none());
    }
}
