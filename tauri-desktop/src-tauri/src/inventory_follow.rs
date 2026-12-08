use crate::{
    refresh_inventory,
    reward_signals::{RewardSignal, RewardTail},
    Library,
};
use std::{
    path::PathBuf,
    sync::Mutex,
    thread,
    time::{Duration, Instant, SystemTime},
};
use tauri::{Emitter, Manager};

const FILE_CHECK_INTERVAL: Duration = Duration::from_secs(12);
const MISSION_SETTLE: Duration = Duration::from_secs(3);

fn check_due(mission_due: &mut Option<Instant>, signals: &[RewardSignal], now: Instant) -> bool {
    if signals.contains(&RewardSignal::MissionEnded) {
        mission_due.get_or_insert(now + MISSION_SETTLE);
    }
    if mission_due.is_some_and(|due| now >= due) {
        *mission_due = None;
        return true;
    }
    signals.contains(&RewardSignal::LoggedIn)
}

fn journal_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("WFHELPER_EE_LOG")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        return Some(path);
    }
    #[cfg(windows)]
    {
        Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Warframe/EE.log"))
    }
    #[cfg(target_os = "linux")]
    {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let relative =
            "steamapps/compatdata/230410/pfx/drive_c/users/steamuser/AppData/Local/Warframe/EE.log";
        [
            ".local/share/Steam",
            ".steam/steam",
            ".steam/root",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            "snap/steam/common/.local/share/Steam",
        ]
        .map(|root| home.join(root).join(relative))
        .into_iter()
        .find(|path| path.is_file())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    None
}

pub(super) fn start(app: &tauri::AppHandle) {
    let app = app.clone();
    let _ = thread::Builder::new()
        .name("wfhelper-inventory-follow".into())
        .spawn(move || {
            let library = app.state::<Mutex<Library>>();
            let mut journal = None;
            let mut first_probe = true;
            let mut mission_due = None;
            let mut last_revision = None;
            let mut file_due = Instant::now();
            let mut probe_due = file_due;

            loop {
                let now = Instant::now();
                let Ok(state) = library.lock() else { break };
                let enabled = !state.inventory_disabled;
                let automatic = enabled && state.inventory_override.is_none();
                drop(state);

                if !automatic {
                    journal = None;
                    mission_due = None;
                    probe_due = now;
                    first_probe = true;
                } else if journal.is_none() && now >= probe_due {
                    journal =
                        journal_path().map(|path| RewardTail::for_inventory(path, first_probe));
                    first_probe = false;
                    probe_due = now + FILE_CHECK_INTERVAL;
                }

                let signals = journal
                    .as_mut()
                    .and_then(|tail| tail.poll(SystemTime::now()).ok())
                    .unwrap_or_default();
                let game_prompt = check_due(&mut mission_due, &signals, now);
                let file_ready = now >= file_due;
                if enabled && (game_prompt || file_ready) {
                    let Ok(mut state) = library.lock() else { break };
                    refresh_selected(&mut state, !file_ready);
                    let revision = state.inventory.revision();
                    drop(state);
                    // A view can accept the export before the background check sees it.
                    if revision != last_revision {
                        last_revision = revision;
                        let _ = app.emit_to("main", "inventory-file-updated", ());
                    }
                }
                if file_ready {
                    file_due = now + FILE_CHECK_INTERVAL;
                }
                thread::sleep(Duration::from_secs(if automatic { 1 } else { 4 }));
            }
        });
}

pub(super) fn reload(app: &tauri::AppHandle, automatic_only: bool) {
    let library = app.state::<Mutex<Library>>();
    if let Ok(mut state) = library.lock() {
        let changed = refresh_selected(&mut state, automatic_only);
        drop(state);
        if changed {
            let _ = app.emit_to("main", "inventory-file-updated", ());
        }
    };
}

fn refresh_selected(library: &mut Library, automatic_only: bool) -> bool {
    (!automatic_only || library.inventory_override.is_none())
        && refresh_inventory(library).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_is_immediate_and_repeated_mission_lines_wait_for_one_delayed_check() {
        let start = Instant::now();
        let mut pending = None;
        assert!(check_due(&mut pending, &[RewardSignal::LoggedIn], start));
        assert!(!check_due(
            &mut pending,
            &[RewardSignal::MissionEnded],
            start
        ));
        assert!(!check_due(
            &mut pending,
            &[RewardSignal::MissionEnded],
            start + Duration::from_secs(2)
        ));
        let due = start + MISSION_SETTLE;
        assert!(check_due(&mut pending, &[], due));
        assert!(!check_due(&mut pending, &[], due + FILE_CHECK_INTERVAL));
    }

    #[test]
    fn file_refresh_keeps_the_last_valid_snapshot_and_respects_the_selected_source() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("inventory.json");
        let mut library = Library {
            inventory_override: Some(path.clone()),
            ..Library::default()
        };
        let write_snapshot = |count| {
            std::fs::write(&path, format!(
                r#"{{"MiscItems":[{{"ItemType":"/Lotus/Types/Items/MiscItems/Ferrite","ItemCount":{count}}}]}}"#
            )).unwrap();
        };
        write_snapshot(7);
        assert!(!refresh_selected(&mut library, true));
        assert!(refresh_selected(&mut library, false));
        let prior = library.inventory.revision().unwrap();
        std::fs::write(&path, "{").unwrap();
        assert!(!refresh_selected(&mut library, false));
        assert_eq!(
            library.inventory.revision().as_deref(),
            Some(prior.as_str())
        );
        write_snapshot(120);
        library.inventory_disabled = true;
        assert!(!refresh_selected(&mut library, false));
        assert_eq!(
            library.inventory.revision().as_deref(),
            Some(prior.as_str())
        );
        library.inventory_disabled = false;
        assert!(refresh_selected(&mut library, false));
        assert_ne!(
            library.inventory.revision().as_deref(),
            Some(prior.as_str())
        );
    }
}
