use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::UNIX_EPOCH;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct WindowState {
    pub(super) bounds: Option<Bounds>,
    #[serde(default)]
    pub(super) pinned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Bounds {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: u32,
    pub(super) height: u32,
}

impl Bounds {
    pub(super) fn sane(self) -> bool {
        (1..=32_768).contains(&self.width)
            && (1..=32_768).contains(&self.height)
            && (-100_000..=100_000).contains(&self.x)
            && (-100_000..=100_000).contains(&self.y)
    }

    fn edges(self) -> (i64, i64, i64, i64) {
        let (x, y) = (i64::from(self.x), i64::from(self.y));
        (x, y, x + i64::from(self.width), y + i64::from(self.height))
    }

    pub(super) fn restore(self, monitors: &[WorkArea]) -> Option<Self> {
        if !self.sane() {
            return None;
        }
        let (left, top, right, bottom) = self.edges();
        let best = monitors
            .iter()
            .filter(|area| area.bounds.sane())
            .max_by_key(|area| {
                let (x, y, x_max, y_max) = area.bounds.edges();
                let overlap = (right.min(x_max) - left.max(x)).max(0)
                    * (bottom.min(y_max) - top.max(y)).max(0);
                let dx = (x - right).max(left - x_max).max(0);
                let dy = (y - bottom).max(top - y_max).max(0);
                (overlap, -(dx * dx + dy * dy))
            })?;
        let (x, y, x_max, y_max) = best.bounds.edges();
        let width = self
            .width
            .clamp(best.min_width.min(best.bounds.width), best.bounds.width);
        let height = self
            .height
            .clamp(best.min_height.min(best.bounds.height), best.bounds.height);
        Some(Self {
            x: left.clamp(x, x_max - i64::from(width)) as i32,
            y: top.clamp(y, y_max - i64::from(height)) as i32,
            width,
            height,
        })
    }
}

pub(super) struct WorkArea {
    pub(super) bounds: Bounds,
    pub(super) min_width: u32,
    pub(super) min_height: u32,
}

fn decode(bytes: &[u8]) -> WindowState {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return WindowState::default();
    };
    WindowState {
        bounds: serde_json::from_value::<Bounds>(value["bounds"].clone())
            .ok()
            .filter(|bounds| bounds.sane()),
        pinned: value["pinned"].as_bool().unwrap_or_default(),
    }
}

pub(super) fn read(path: &Path) -> WindowState {
    let mut buffer = Vec::new();
    if fs::File::open(path)
        .and_then(|file| file.take(2049).read_to_end(&mut buffer))
        .is_err()
        || buffer.len() > 2048
    {
        return WindowState::default();
    }
    decode(&buffer)
}

pub(super) fn patch(path: &Path, update: impl FnOnce(&mut WindowState)) -> io::Result<()> {
    let _guard = lock(path)?;
    let previous = read(path);
    let mut next = previous;
    update(&mut next);
    if next != previous {
        write(path, next)?;
    }
    Ok(())
}

pub(super) fn lock(path: &Path) -> io::Result<fs::File> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing World window state directory"))?;
    fs::create_dir_all(dir)?;
    let guard = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    guard.lock()?;
    Ok(guard)
}

pub(super) fn write(path: &Path, state: impl Serialize) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing World window state directory"))?;
    fs::create_dir_all(dir)?;
    let nonce = UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
    let staged = dir.join(format!(".world-window-{}-{nonce}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)?;
    let result = serde_json::to_writer(&mut file, &state)
        .map_err(io::Error::other)
        .and_then(|_| file.flush())
        .and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&staged, path));
    if result.is_err() {
        let _ = fs::remove_file(staged);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_geometry_inside_the_surviving_monitor_work_area() {
        let old = Bounds {
            x: -1800,
            y: 30,
            width: 1400,
            height: 900,
        };
        let left = WorkArea {
            bounds: Bounds {
                x: -1600,
                y: 0,
                width: 1600,
                height: 900,
            },
            min_width: 520,
            min_height: 360,
        };
        let primary = WorkArea {
            bounds: Bounds {
                x: 0,
                y: 40,
                width: 1100,
                height: 640,
            },
            min_width: 780,
            min_height: 540,
        };
        assert_eq!(
            old.restore(&[left, primary]),
            Some(Bounds {
                x: -1600,
                y: 0,
                ..old
            })
        );
        let primary = WorkArea {
            bounds: Bounds {
                x: 0,
                y: 40,
                width: 1100,
                height: 640,
            },
            min_width: 780,
            min_height: 540,
        };
        let tiny = Bounds {
            x: 900,
            y: 540,
            width: 300,
            height: 200,
        };
        assert_eq!(
            tiny.restore(std::slice::from_ref(&primary)),
            Some(Bounds {
                x: 320,
                y: 140,
                width: 780,
                height: 540
            })
        );
        assert_eq!(
            old.restore(&[primary]),
            Some(Bounds {
                x: 0,
                y: 40,
                width: 1100,
                height: 640
            })
        );
    }

    #[test]
    fn rejects_bad_geometry_without_losing_valid_pin_preference() {
        assert_eq!(
            decode(br#"{"pinned":true,"bounds":{"x":0,"y":0,"width":0,"height":1200}}"#),
            WindowState {
                bounds: None,
                pinned: true
            }
        );
        assert_eq!(
            decode(br#"{"pinned":"true","bounds":{"x":100,"y":-80,"width":800,"height":600}}"#),
            WindowState {
                bounds: Some(Bounds {
                    x: 100,
                    y: -80,
                    width: 800,
                    height: 600
                }),
                pinned: false
            }
        );
        assert_eq!(decode(b"bad"), WindowState::default());
    }

    #[test]
    fn pin_and_geometry_survive_reopening_the_record() {
        let dir = std::env::temp_dir().join(format!(
            "wfhelper-window-state-{}-{}",
            std::process::id(),
            UNIX_EPOCH.elapsed().unwrap().as_nanos(),
        ));
        let path = dir.join("cycles.json");
        let bounds = Some(Bounds {
            x: 12,
            y: 30,
            width: 800,
            height: 620,
        });
        assert_eq!(read(&path), WindowState::default());
        let pinned = WindowState {
            bounds,
            pinned: true,
        };
        std::thread::scope(|scope| {
            let one = scope.spawn(|| patch(&path, |state| state.bounds = bounds).unwrap());
            let two = scope.spawn(|| patch(&path, |state| state.pinned = true).unwrap());
            one.join().unwrap();
            two.join().unwrap();
        });
        assert_eq!(read(&path), pinned);
        let unpinned = WindowState {
            pinned: false,
            ..pinned
        };
        patch(&path, |state| state.pinned = false).unwrap();
        assert_eq!(read(&path), unpinned);
        fs::remove_file(path.with_extension("lock")).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
