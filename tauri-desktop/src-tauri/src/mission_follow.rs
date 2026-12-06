use super::{archive_path, archive_rows, ArchiveImport, Parser, MAX_BYTES, MAX_RUNS};
use serde_json::{json, Value};
use std::fs::{File, Metadata};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use tauri_plugin_dialog::DialogExt;

const PROBE: u64 = 512;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    created: Option<SystemTime>,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    file_id: (u64, u64),
}

impl Stamp {
    fn from_metadata(metadata: Metadata) -> Result<Self, String> {
        if !metadata.is_file() || metadata.len() > MAX_BYTES {
            return Err("Choisis un journal de 32 Mio au maximum.".into());
        }
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            len: metadata.len(),
            created: metadata.created().ok(),
            modified: metadata.modified().ok(),
            #[cfg(unix)]
            file_id: (metadata.dev(), metadata.ino()),
        })
    }

    fn same_file(self, next: Self) -> bool {
        #[cfg(unix)]
        if self.file_id != next.file_id {
            return false;
        }
        self.created == next.created
    }
}

#[derive(PartialEq, Eq)]
struct Continuity {
    start: u64,
    end: u64,
}

impl Continuity {
    fn read(file: &mut File, end: u64) -> io::Result<Self> {
        let amount = PROBE.min(end) as usize;
        let mut bytes = [0; PROBE as usize];
        let mut digest = |file: &mut File, offset| {
            file.seek(SeekFrom::Start(offset))?;
            file.read_exact(&mut bytes[..amount])?;
            let mut hasher = DefaultHasher::new();
            bytes[..amount].hash(&mut hasher);
            Ok::<_, io::Error>(hasher.finish())
        };
        Ok(Self {
            start: digest(file, 0)?,
            end: digest(file, end - amount as u64)?,
        })
    }

    fn matches(&self, file: &mut File, end: u64) -> io::Result<bool> {
        Ok(*self == Self::read(file, end)?)
    }
}

pub(super) struct Source {
    path: PathBuf,
    stamp: Option<Stamp>,
    continuity: Option<Continuity>,
    offset: u64,
    parser: Parser,
    revision: u32,
    archived_revision: Option<u32>,
}

impl Source {
    pub(super) fn open(path: PathBuf, revision: u32) -> Result<Self, String> {
        let mut source = Self {
            path,
            stamp: None,
            continuity: None,
            offset: 0,
            parser: Parser::default(),
            revision,
            archived_revision: None,
        };
        source.refresh()?;
        Ok(source)
    }

    pub(super) fn refresh(&mut self) -> Result<bool, String> {
        let read_error = |_| "Lecture du journal impossible.";
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.stamp = None;
                return Err("Le journal suivi est introuvable.".into());
            }
            Err(_) => return Err("Lecture du journal impossible.".into()),
        };
        let stamp = Stamp::from_metadata(file.metadata().map_err(read_error)?)?;
        let continuous = match (&self.continuity, self.stamp) {
            (Some(probe), Some(old)) if old.same_file(stamp) && old.len <= stamp.len => {
                // A same-size edit triggers a full replay even if it missed both probes.
                (old.len != stamp.len || old.modified == stamp.modified)
                    && probe.matches(&mut file, old.len).map_err(read_error)?
            }
            _ => false,
        };
        if continuous && self.stamp == Some(stamp) {
            return Ok(false);
        }

        let offset = if continuous { self.offset } else { 0 };
        file.seek(SeekFrom::Start(offset)).map_err(read_error)?;
        let mut bytes = Vec::new();
        (&mut file)
            .take(stamp.len - offset)
            .read_to_end(&mut bytes)
            .map_err(read_error)?;
        let continuity = Continuity::read(&mut file, stamp.len).map_err(read_error)?;
        let path_stamp = Stamp::from_metadata(self.path.metadata().map_err(read_error)?)?;
        if bytes.len() as u64 != stamp.len - offset
            || Stamp::from_metadata(file.metadata().map_err(read_error)?)? != stamp
            || path_stamp != stamp
        {
            return Err("Le journal est en cours de réécriture.".into());
        }

        let complete = bytes
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(0, |index| index + 1);
        let mut parser = if continuous {
            self.parser.clone()
        } else {
            Parser::default()
        };
        for line in bytes[..complete].split(|&byte| byte == b'\n') {
            parser.line(line)?;
        }
        if parser.snapshot().count() > MAX_RUNS {
            return Err("Le journal contient plus de 10 000 segments de mission.".into());
        }
        let changed = self.parser.snapshot().ne(parser.snapshot());
        self.stamp = Some(stamp);
        self.continuity = Some(continuity);
        self.offset = offset + complete as u64;
        self.parser = parser;
        Ok(changed)
    }

    fn archive(&mut self, path: &Path) -> Result<Option<ArchiveImport>, String> {
        if self.archived_revision == Some(self.revision) {
            return Ok(None);
        }
        let report = archive_rows(path, self.parser.snapshot())?;
        self.archived_revision = Some(self.revision);
        Ok(Some(report))
    }

    pub(super) fn report(&self, seen: Option<u32>, warning: Option<String>) -> Value {
        let snapshot = (seen != Some(self.revision))
            .then(|| json!({"rows": self.parser.snapshot().collect::<Vec<_>>()}));
        json!({
            "filename": self.path.file_name().unwrap_or_default().to_string_lossy(),
            "revision": self.revision,
            "snapshot": snapshot,
            "warning": warning,
        })
    }
}

struct Follow {
    source: Option<Source>,
    revision: u32,
}

static FOLLOW: Mutex<Follow> = Mutex::new(Follow {
    source: None,
    revision: 0,
});
const LOCK_ERROR: &str = "Suivi de la mission temporairement indisponible.";

#[tauri::command]
pub(crate) async fn choose_mission_log(
    window: tauri::WebviewWindow,
) -> Result<Option<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Choisir le journal Warframe à suivre")
            .add_filter("Journaux", &["log", "txt"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file
            .into_path()
            .map_err(|_| "Journal local indisponible.")?;
        let mut state = FOLLOW.lock().map_err(|_| LOCK_ERROR)?;
        let revision = state.revision.wrapping_add(1);
        let source = Source::open(path, revision)?;
        let report = source.report(None, None);
        state.revision = revision;
        state.source = Some(source);
        Ok(Some(report))
    })
    .await
    .map_err(|_| LOCK_ERROR.to_owned())?
}

#[tauri::command]
pub(crate) async fn poll_mission_log(
    app: tauri::AppHandle,
    seen: Option<u32>,
    auto_archive: Option<bool>,
) -> Result<Option<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut state = FOLLOW.lock().map_err(|_| LOCK_ERROR)?;
        let Follow { source, revision } = &mut *state;
        let Some(source) = source else {
            return Ok(None);
        };
        let archive_selected = auto_archive == Some(true) && seen == Some(source.revision);
        let warning = match source.refresh() {
            Ok(true) => {
                *revision = revision.wrapping_add(1);
                source.revision = *revision;
                None
            }
            Ok(false) => None,
            Err(error) => Some(error),
        };
        let can_archive = archive_selected && warning.is_none();
        let mut report = source.report(seen, warning);
        if can_archive {
            match archive_path(&app).and_then(|path| source.archive(&path)) {
                Ok(Some(imported)) => report["archive_import"] = json!(imported),
                Ok(None) => (),
                Err(error) => report["archive_error"] = json!(error),
            }
        }
        Ok(Some(report))
    })
    .await
    .map_err(|_| LOCK_ERROR.to_owned())?
}

#[tauri::command]
pub(crate) fn stop_mission_log() -> Result<(), String> {
    FOLLOW.lock().map_err(|_| LOCK_ERROR)?.source = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    const HEADER: &str =
        "0.000 Sys [Diag]: Current time: Fri Jul 04 10:34:56 2026 [UTC: Fri Jul 04 10:34:56 2026]\n";
    const START: &str = "1.000 Game [Info]: OnStateStarted, mission type=MT_CAPTURE\n";
    const END: &str = "2.000 Sys [Info]: EOM missionLocationUnlocked=1\n";

    fn append(path: &std::path::Path, content: &[u8]) {
        fs::OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(content)
            .unwrap();
    }

    fn rows(source: &Source) -> Value {
        source.report(None, None)["snapshot"]["rows"].clone()
    }

    #[test]
    fn append_resumes_at_complete_line_across_utf8_and_repeated_end() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("EE.log");
        let initial = format!("{HEADER}{START}");
        fs::write(
            &path,
            format!("{initial}1.500 Script [Info]: fixture").as_bytes(),
        )
        .unwrap();
        append(&path, &[0xc3]);
        let mut source = Source::open(path.clone(), 1).unwrap();
        assert_eq!(source.offset, initial.len() as u64);
        assert_eq!(rows(&source)[0]["outcome"], "open");
        append(&path, &[0xa9, b'\n']);
        append(&path, END.trim_end().as_bytes());
        assert!(!source.refresh().unwrap());
        assert_eq!(rows(&source)[0]["outcome"], "open");
        append(&path, b"\n");
        assert!(source.refresh().unwrap());
        assert_eq!(rows(&source)[0]["outcome"], "committed");
        append(&path, END.as_bytes());
        assert!(!source.refresh().unwrap());
        assert_eq!(rows(&source).as_array().unwrap().len(), 1);
    }

    #[test]
    fn automatic_archive_retries_without_adding_incomplete_or_duplicate_missions() {
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("EE.log");
        let archive = temp.path().join("missions.json");
        fs::write(&log, format!("{HEADER}{START}{}", END.trim_end())).unwrap();
        let mut source = Source::open(log.clone(), 1).unwrap();
        assert_eq!(source.archive(&archive).unwrap().unwrap().added, 0);
        assert!(!archive.exists());

        append(&log, b"\n");
        assert!(source.refresh().unwrap());
        source.revision += 1;
        fs::write(&archive, "invalid archive").unwrap();
        assert!(source.archive(&archive).is_err());
        assert_eq!(fs::read_to_string(&archive).unwrap(), "invalid archive");
        fs::remove_file(&archive).unwrap();
        assert_eq!(source.archive(&archive).unwrap().unwrap().added, 1);
        assert!(source.archive(&archive).unwrap().is_none());

        let mut reopened = Source::open(log, 3).unwrap();
        let report = reopened.archive(&archive).unwrap().unwrap();
        assert_eq!((report.added, report.duplicates), (0, 1));
    }

    #[test]
    fn same_size_rewrite_and_rotation_cannot_close_a_previous_pending_mission() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("EE.log");
        let full = format!("{HEADER}{START}");
        fs::write(&path, full.as_bytes()).unwrap();
        let mut source = Source::open(path.clone(), 1).unwrap();
        let replacement = format!("{HEADER}{END}");
        assert!(full.len() > replacement.len());
        let replacement = format!(
            "{replacement}{}",
            "\n".repeat(full.len() - replacement.len())
        );
        fs::write(&path, replacement.as_bytes()).unwrap();
        assert!(source.refresh().unwrap());
        assert_eq!(rows(&source), json!([]));
        fs::write(&path, full.as_bytes()).unwrap();
        assert!(source.refresh().unwrap());
        assert_eq!(rows(&source)[0]["outcome"], "open");
        fs::write(&path, END.as_bytes()).unwrap();
        assert!(source.refresh().unwrap());
        assert_eq!(rows(&source), json!([]));
        fs::write(&path, full.as_bytes()).unwrap();
        assert!(source.refresh().unwrap());
        fs::rename(&path, temp.path().join("old.log")).unwrap();
        assert!(source.refresh().is_err());
        assert_eq!(rows(&source)[0]["outcome"], "open");
        fs::write(&path, replacement.as_bytes()).unwrap();
        assert!(source.refresh().unwrap());
        assert_eq!(rows(&source), json!([]));
    }

    #[test]
    fn appended_restart_clears_old_start_and_accepts_new_session_once() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("EE.log");
        fs::write(&path, format!("{HEADER}{START}")).unwrap();
        let mut source = Source::open(path.clone(), 1).unwrap();
        append(&path, format!("{HEADER}{END}{START}{END}").as_bytes());
        assert!(source.refresh().unwrap());
        assert_eq!(rows(&source)[0]["outcome"], "reset");
        assert_eq!(rows(&source)[1]["outcome"], "committed");
        assert!(!source.refresh().unwrap());
        assert_eq!(rows(&source).as_array().unwrap().len(), 2);
    }
}
