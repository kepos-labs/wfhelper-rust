use serde_json::{json, Value};
use std::fs::{File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use tauri_plugin_dialog::DialogExt;

const MAX_BYTES: usize = 32 * 1024 * 1024;
type Parse = fn(&str) -> Result<Value, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    length: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn from_metadata(metadata: Metadata) -> Result<Self, String> {
        if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
            return Err("Choisis un fichier d’historique de 32 Mio au maximum.".into());
        }
        Ok(Self {
            length: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }

    fn read(path: &Path) -> Result<Self, String> {
        Self::from_metadata(path.metadata().map_err(|error| error.to_string())?)
    }
}

pub(crate) struct Source {
    path: PathBuf,
    stamp: FileStamp,
    pub(crate) snapshot: Value,
    revision: u32,
}

impl Source {
    fn load(path: &Path, stamp: FileStamp, parse: Parse) -> Result<Value, String> {
        let file = File::open(path).map_err(|error| error.to_string())?;
        let mut content = String::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut content)
            .map_err(|error| error.to_string())?;
        if content.len() as u64 != stamp.length || FileStamp::read(path)? != stamp {
            return Err("Le fichier est en cours de réécriture.".into());
        }
        parse(&content)
    }

    pub(crate) fn open(path: PathBuf, revision: u32, parse: Parse) -> Result<Self, String> {
        let stamp = FileStamp::read(&path)?;
        let snapshot = Self::load(&path, stamp, parse)?;
        Ok(Self {
            path,
            stamp,
            snapshot,
            revision,
        })
    }

    pub(crate) fn refresh(&mut self, parse: Parse) -> Result<bool, String> {
        let stamp = FileStamp::read(&self.path)?;
        if stamp.modified.is_some() && stamp == self.stamp {
            return Ok(false);
        }
        let next = Self::load(&self.path, stamp, parse)?;
        self.stamp = stamp;
        if self.snapshot == next {
            return Ok(false);
        }
        self.snapshot = next;
        Ok(true)
    }

    pub(crate) fn report(&self, seen: Option<u32>, warning: Option<String>) -> Value {
        json!({
            "filename": self.path.file_name().unwrap_or_default().to_string_lossy(),
            "revision": self.revision,
            "snapshot": if seen == Some(self.revision) { None } else { Some(&self.snapshot) },
            "warning": warning,
        })
    }
}

#[derive(Default)]
pub(crate) struct Follow {
    revision: u32,
    source: Option<Source>,
}

impl Follow {
    pub(crate) const fn new() -> Self {
        Self {
            revision: 0,
            source: None,
        }
    }

    fn choose(&mut self, path: PathBuf, parse: Parse) -> Result<Value, String> {
        let revision = self.revision.wrapping_add(1);
        let source = Source::open(path, revision, parse)?;
        let report = source.report(None, None);
        self.revision = revision;
        self.source = Some(source);
        Ok(report)
    }

    fn poll(&mut self, seen: Option<u32>, parse: Parse) -> Option<Value> {
        let source = self.source.as_mut()?;
        let warning = match source.refresh(parse) {
            Ok(true) => {
                self.revision = self.revision.wrapping_add(1);
                source.revision = self.revision;
                None
            }
            Ok(false) => None,
            Err(error) => Some(error),
        };
        Some(source.report(seen, warning))
    }
}

pub(crate) async fn choose(
    window: tauri::WebviewWindow,
    follow: &'static Mutex<Follow>,
    title: &'static str,
    parse: Parse,
) -> Result<Option<Value>, String> {
    choose_file(window, follow, title, "Fichiers JSON", &["json"], parse).await
}

pub(crate) async fn choose_file(
    window: tauri::WebviewWindow,
    follow: &'static Mutex<Follow>,
    title: &'static str,
    filter: &'static str,
    extensions: &'static [&'static str],
    parse: Parse,
) -> Result<Option<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title(title)
            .add_filter(filter, extensions)
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|error| error.to_string())?;
        let mut follow = follow.lock().map_err(|error| error.to_string())?;
        follow.choose(path, parse).map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) async fn poll(
    follow: &'static Mutex<Follow>,
    seen: Option<u32>,
    parse: Parse,
) -> Result<Option<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut follow = follow.lock().map_err(|error| error.to_string())?;
        Ok(follow.poll(seen, parse))
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn stop(follow: &Mutex<Follow>) -> Result<(), String> {
    follow.lock().map_err(|error| error.to_string())?.source = None;
    Ok(())
}
