use super::{panel_for_label, state};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::Path;

const CAPACITY: usize = 20;
const MAX_NAME: usize = 60;
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Stored {
    pub(super) name: String,
    pub(super) panels: BTreeMap<String, state::WindowState>,
}

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct Workspaces {
    pub(super) entries: Vec<Stored>,
    pub(super) restore_on_launch: Option<String>,
}

impl Workspaces {
    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let value: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|_| "Le fichier des espaces est illisible. Il a été préservé.")?;
        let rows = value["entries"]
            .as_array()
            .ok_or("Le fichier des espaces est illisible. Il a été préservé.")?;
        let mut names = BTreeSet::new();
        let entries: Vec<Stored> = rows
            .iter()
            .filter_map(|row| {
                let name = valid_name(row["name"].as_str()?)?;
                let source = row["panels"].as_object()?;
                // Ignore retired targets. Do not equate an entirely obsolete set with an
                // intentionally empty workspace that should close every current window.
                let panels: BTreeMap<_, _> = source
                    .iter()
                    .filter_map(|(id, state)| {
                        panel_for_label(&format!("world-{id}"))?;
                        let mut state: state::WindowState =
                            serde_json::from_value(state.clone()).ok()?;
                        state.bounds = state.bounds.filter(|bounds| bounds.sane());
                        Some((id.clone(), state))
                    })
                    .collect();
                if panels.is_empty() && !source.is_empty() || !names.insert(name.to_lowercase()) {
                    return None;
                }
                Some(Stored {
                    name: name.to_owned(),
                    panels,
                })
            })
            .take(CAPACITY)
            .collect();
        let restore_on_launch = value["restore_on_launch"]
            .as_str()
            .filter(|name| {
                entries
                    .iter()
                    .any(|entry| entry.name == *name && !entry.panels.is_empty())
            })
            .map(str::to_owned);
        Ok(Self {
            entries,
            restore_on_launch,
        })
    }

    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let file = match fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error.to_string()),
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(
                "Le fichier des espaces dépasse la taille maximale. Il a été préservé.".into(),
            );
        }
        Self::decode(&bytes)
    }

    pub(super) fn save(&mut self, entry: Stored) -> Result<(), String> {
        if self
            .entries
            .iter()
            .any(|other| other.name.to_lowercase() == entry.name.to_lowercase())
        {
            return Err("Ce nom est déjà utilisé.".into());
        }
        if self.entries.len() == CAPACITY {
            return Err(format!(
                "Supprime un espace pour en enregistrer un autre. Limite de {CAPACITY} espaces."
            ));
        }
        self.entries.push(entry);
        Ok(())
    }

    pub(super) fn get(&self, name: &str) -> Result<&Stored, String> {
        self.entries
            .iter()
            .find(|row| row.name == name)
            .ok_or_else(|| "Cet espace n’existe plus.".into())
    }

    pub(super) fn remove(&mut self, name: &str) -> Result<(), String> {
        self.get(name)?;
        self.entries.retain(|row| row.name != name);
        if self.restore_on_launch.as_deref() == Some(name) {
            self.restore_on_launch = None;
        }
        Ok(())
    }

    pub(super) fn set_startup(&mut self, name: Option<String>) -> Result<(), String> {
        if let Some(name) = &name {
            if self.get(name)?.panels.is_empty() {
                return Err("Cet espace ne contient aucun panneau à rouvrir au démarrage.".into());
            }
        }
        self.restore_on_launch = name;
        Ok(())
    }

    pub(super) fn startup(&self) -> Option<&Stored> {
        self.get(self.restore_on_launch.as_deref()?).ok()
    }
}

pub(super) fn valid_name(name: &str) -> Option<&str> {
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= MAX_NAME && !name.chars().any(char::is_control))
        .then_some(name)
}

pub(super) fn extra_panels<'a>(
    live: impl Iterator<Item = &'a str>,
    workspace: &Stored,
) -> BTreeSet<&'a str> {
    live.filter(|id| !workspace.panels.contains_key(*id))
        .collect()
}

pub(super) fn acquire_startup_lock(path: &Path) -> Option<fs::File> {
    let dir = path.parent()?;
    fs::create_dir_all(dir).ok()?;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("world-workspace-session.lock"))
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn captured_set_updates_existing_panels_and_closes_extras_after_reopening_storage() {
        let directory = std::env::temp_dir().join(format!(
            "wfhelper-workspaces-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let path = directory.join("workspaces.json");
        let primary = state::WindowState {
            pinned: true,
            bounds: Some(state::Bounds {
                x: -300,
                y: 80,
                width: 900,
                height: 610,
            }),
        };
        let capture = Stored {
            name: "Fissures et Baro".into(),
            panels: BTreeMap::from([
                ("fissures".into(), primary),
                ("baro".into(), state::WindowState::default()),
            ]),
        };
        let mut saved = Workspaces::read(&path).unwrap();
        saved.save(capture.clone()).unwrap();
        state::write(&path, &saved).unwrap();
        let mut reopened = Workspaces::read(&path).unwrap();
        let selected = reopened.get(&capture.name).unwrap();
        assert_eq!(*selected, capture);
        assert_eq!(
            extra_panels(["fissures", "cycles"].into_iter(), selected),
            BTreeSet::from(["cycles"])
        );
        assert_eq!(selected.panels["fissures"], primary);
        assert!(selected.panels.contains_key("baro"));
        reopened.remove(&capture.name).unwrap();
        state::write(&path, &reopened).unwrap();
        assert!(Workspaces::read(&path).unwrap().get(&capture.name).is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn corrupted_or_retired_targets_cannot_be_applied_as_an_empty_workspace() {
        let content = json!({"entries":[
            {"name":"Retired","panels":{"retired":{"pinned":true}}},
            {"name":"Empty","panels":{}},
            {"name":"Repair","panels":{"cycles":{"pinned":true,"bounds":{"x":0,"y":0,"width":0,"height":120}}}},
            {"name":"empty","panels":{"fissures":{"pinned":false}}}
        ]});
        let stored = Workspaces::decode(content.to_string().as_bytes()).unwrap();
        assert!(stored.get("Retired").is_err());
        let empty = stored.get("Empty").unwrap();
        assert_eq!(
            extra_panels(["cycles"].into_iter(), empty),
            BTreeSet::from(["cycles"])
        );
        let repaired = stored.get("Repair").unwrap().panels["cycles"];
        assert!(repaired.pinned);
        assert_eq!(repaired.bounds, None);
        assert_eq!(stored.entries.len(), 2);
        assert!(Workspaces::decode(b"{}").is_err());
        assert!(valid_name("  ").is_none());
        assert!(valid_name(&"é".repeat(61)).is_none());
    }
    #[test]
    fn startup_is_optional_and_deleting_the_selected_space_clears_the_setting() {
        let baseline = json!({"entries":[
            {"name":"Baro","panels":{"baro":{"pinned":true}}},
            {"name":"Fissures","panels":{"fissures":{"pinned":false}}},
            {"name":"Empty","panels":{}}
        ]});
        let mut stored = Workspaces::decode(baseline.to_string().as_bytes()).unwrap();
        assert!(stored.startup().is_none());
        assert!(stored.set_startup(Some("Missing".into())).is_err());
        assert!(stored.set_startup(Some("Empty".into())).is_err());
        stored.set_startup(Some("Baro".into())).unwrap();
        let mut reopened = Workspaces::decode(&serde_json::to_vec(&stored).unwrap()).unwrap();
        assert_eq!(reopened.startup().unwrap().name, "Baro");
        reopened.remove("Fissures").unwrap();
        assert!(reopened.startup().is_some());
        reopened.remove("Baro").unwrap();
        assert!(reopened.startup().is_none());
        stored.set_startup(None).unwrap();
        assert!(stored.startup().is_none());
        let unknown = json!({"entries":[],"restore_on_launch":"Retired"});
        assert!(Workspaces::decode(unknown.to_string().as_bytes())
            .unwrap()
            .startup()
            .is_none());
    }

    #[test]
    fn startup_lock_excludes_a_second_restore_until_the_session_ends() {
        let directory = std::env::temp_dir().join(format!(
            "wfhelper-workspace-session-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let path = directory.join("workspaces.json");
        let first = acquire_startup_lock(&path).unwrap();
        assert!(acquire_startup_lock(&path).is_none());
        drop(first);
        assert!(acquire_startup_lock(&path).is_some());
        fs::remove_file(directory.join("world-workspace-session.lock")).unwrap();
        fs::remove_dir(directory).unwrap();
    }
}
