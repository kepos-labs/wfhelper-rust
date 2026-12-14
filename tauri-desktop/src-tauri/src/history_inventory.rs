use chrono::{DateTime, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use wfhelper_rust::{
    relics,
    stats::{DailyStats, DayBasis, ResourceDay, StatsHistory},
    Inventory,
};

const DAYS: usize = 365;
const FILE_LIMIT: u64 = 2 * 1024 * 1024;
const FIELDS: &[(&str, &str)] = &[
    ("plat", "PremiumCredits"),
    ("credits", "RegularCredits"),
    ("endo", "FusionPoints"),
    ("regalAya", "PrimeTokens"),
];
const MATERIALS: &[(&str, &str)] = &[
    ("ducats", "PrimeBucks"),
    ("aya", "SchismKey"),
    ("vitus", "Elitium"),
    ("kuva", "Kuva"),
    ("voidTraces", "VoidTearDrop"),
    ("steelEssence", "SteelEssence"),
    ("rivenSliver", "RivenFragment"),
    ("vosfor", "DistillPoints"),
    ("nitain", "Alertium"),
    ("forma", "Forma"),
    ("argonCrystal", "ArgonCrystal"),
    ("orokinCell", "OrokinCell"),
    ("tellurium", "Tellurium"),
    ("somaticFibers", "MemoryCryptoFragment"),
    ("hexenon", "ConcentratedGas"),
    ("narmerIsoplast", "NarmerBountyResource"),
];

#[derive(Clone, Default, Serialize, Deserialize)]
struct Day {
    latest: u128,
    values: BTreeMap<String, Reading>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relics_opened: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Reading {
    delta: i64,
    balance: u64,
}

type Days = BTreeMap<String, Day>;

pub(crate) struct Recorder {
    path: PathBuf,
    days: Option<Days>,
    observed_day: Option<NaiveDate>,
    observed: BTreeMap<String, u64>,
    observed_account: Option<String>,
    observed_relics: Option<u64>,
    observed_source: Option<PathBuf>,
    pub(crate) warning: Option<String>,
}

impl Recorder {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            days: None,
            observed_day: None,
            observed: BTreeMap::new(),
            observed_account: None,
            observed_relics: None,
            observed_source: None,
            warning: None,
        }
    }

    pub(crate) fn reset_source(&mut self) {
        self.observed.clear();
        self.observed_day = None;
        self.observed_account = None;
        self.observed_relics = None;
        self.observed_source = None;
    }

    pub(crate) fn accept(&mut self, inventory: &Inventory) {
        self.accept_at(inventory, Local::now());
    }

    fn accept_at(&mut self, inventory: &Inventory, now: DateTime<Local>) {
        let Some(modified) = inventory.modified() else {
            return;
        };
        let Ok(revision) = modified.duration_since(UNIX_EPOCH) else {
            return;
        };
        let modified = DateTime::<Local>::from(modified);
        // A historical export or a file left over from yesterday is not evidence
        // of a new play day. Future-dated files cannot advance the accepted revision.
        if modified.date_naive() != now.date_naive() || modified > now {
            return;
        }
        let source = inventory.source_path();
        if self.observed_source.as_deref() != source {
            self.reset_source();
            self.observed_source = source.map(Path::to_owned);
        }
        self.warning = self
            .record(
                now.date_naive(),
                revision.as_nanos(),
                inventory.snapshot(),
                relic_total(inventory),
            )
            .err();
    }

    fn record(
        &mut self,
        date: NaiveDate,
        revision: u128,
        snapshot: &Value,
        relic_total: Option<u64>,
    ) -> Result<bool, String> {
        self.load()?;
        let days = self.days.as_ref().expect("historique chargé");
        let key = date.to_string();
        let existing = days.get(&key);
        let mut day = existing.cloned().unwrap_or_default();
        // A file from an earlier process or another source can have an equal or
        // older timestamp. The next fresh revision is the first usable baseline.
        if existing.is_some() && revision <= day.latest {
            return Ok(false);
        }
        let account = account_marker(snapshot).map(str::to_ascii_lowercase);
        let same_observation = self.observed_day == Some(date) && self.observed_account == account;
        let mut observed = if same_observation {
            self.observed.clone()
        } else {
            BTreeMap::new()
        };
        for (resource, balance) in readings(snapshot) {
            let previous = observed
                .insert(resource.clone(), balance)
                .unwrap_or(balance);
            let delta = i128::from(balance) - i128::from(previous);
            let prior = day.values.get(&resource).map_or(0, |reading| reading.delta);
            let total =
                (i128::from(prior) + delta).clamp(i128::from(i64::MIN), i128::from(i64::MAX));
            day.values.insert(
                resource,
                Reading {
                    delta: total as i64,
                    balance,
                },
            );
        }
        let previous_relics = if same_observation {
            self.observed_relics
        } else {
            None
        };
        if let Some(total) = relic_total {
            let used = previous_relics.map_or(0, |previous| previous.saturating_sub(total));
            day.relics_opened = Some(day.relics_opened.unwrap_or_default().saturating_add(used));
        }
        if day.values.is_empty() && day.relics_opened.is_none() {
            return Ok(false);
        }
        day.latest = revision;
        let mut next = days.clone();
        next.insert(key, day);
        while next.len() > DAYS {
            next.pop_first();
        }
        save(&self.path, &next)?;
        self.days = Some(next);
        self.observed = observed;
        self.observed_day = Some(date);
        self.observed_account = account;
        self.observed_relics = relic_total.or(previous_relics);
        Ok(true)
    }

    pub(crate) fn load(&mut self) -> Result<(), String> {
        if self.days.is_some() {
            return Ok(());
        }
        let mut file = match File::open(&self.path) {
            Ok(file) => file.take(FILE_LIMIT + 1),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.days = Some(Days::new());
                return Ok(());
            }
            Err(error) => return Err(error.to_string()),
        };
        let mut raw = Vec::new();
        file.read_to_end(&mut raw)
            .map_err(|error| error.to_string())?;
        if raw.len() as u64 > FILE_LIMIT {
            return Err("Historique local trop volumineux.".into());
        }
        self.days = Some(serde_json::from_slice(&raw).map_err(|_| "Historique local illisible.")?);
        Ok(())
    }

    pub(crate) fn history(&self) -> StatsHistory {
        let entries = self
            .days
            .iter()
            .flatten()
            .map(|(date, day)| DailyStats {
                date: date.clone(),
                relics_opened: day.relics_opened,
                days_played: 1,
                daily_trades: None,
                resources: day
                    .values
                    .iter()
                    .map(|(id, reading)| {
                        (
                            id.clone(),
                            ResourceDay {
                                delta: reading.delta,
                                balance: Some(reading.balance),
                            },
                        )
                    })
                    .collect(),
            })
            .collect();
        StatsHistory {
            basis: DayBasis::Local,
            entries,
        }
    }

    pub(crate) fn revision(&self) -> Option<String> {
        let (day, reading) = self.days.as_ref()?.last_key_value()?;
        Some(format!("{day}:{}", reading.latest))
    }
}

fn relic_total(inventory: &Inventory) -> Option<u64> {
    // The usual relic collection must be observed explicitly. The accepted
    // projection can also contain copies mirrored in MiscItems or Recipes.
    inventory.snapshot()["LevelKeys"].as_array()?;
    relics::owned(&inventory.rows)
        .into_iter()
        .try_fold(0_u64, |total, (_, count)| total.checked_add(count))
}

pub(crate) fn account_marker(snapshot: &Value) -> Option<&str> {
    let value = snapshot
        .get("AccountId")
        .or_else(|| snapshot.get("AccountID"))?;
    let id = value.as_str().or_else(|| value["$oid"].as_str())?;
    (id.len() == 24 && id.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(id)
}

fn readings(snapshot: &Value) -> BTreeMap<String, u64> {
    let mut result = BTreeMap::new();
    for (resource, key) in FIELDS {
        if let Some(balance) = snapshot[*key].as_u64() {
            result.insert((*resource).into(), balance);
        }
    }
    if let Some(items) = snapshot["MiscItems"].as_array() {
        let mut totals: BTreeMap<&str, Option<u64>> = BTreeMap::new();
        for item in items {
            if let Some(id) = item["ItemType"].as_str() {
                let count = item.get("ItemCount").map_or(Some(1), Value::as_u64);
                let total = totals.entry(id).or_insert(Some(0));
                *total = total
                    .zip(count)
                    .and_then(|(prior, count)| prior.checked_add(count));
            }
        }
        let balance = |id: &str| totals.get(id).copied().unwrap_or(Some(0));
        for (resource, suffix) in MATERIALS {
            if let Some(value) = balance(format!("/Lotus/Types/Items/MiscItems/{suffix}").as_str())
            {
                result.insert((*resource).into(), value);
            }
        }
        for (resource, id) in [
            (
                "cetusWisp",
                "/Lotus/Types/Gameplay/Eidolon/Resources/CetusWispItem",
            ),
            (
                "pathosClamp",
                "/Lotus/Types/Gameplay/Duviri/Resource/DuviriDragonDropItem",
            ),
        ] {
            if let Some(value) = balance(id) {
                result.insert(resource.into(), value);
            }
        }
    }
    result
}

fn save(path: &Path, days: &Days) -> Result<(), String> {
    write_json_atomically(path, days)
}

pub(crate) fn write_json_atomically(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let parent = path.parent().ok_or("Dossier d’historique indisponible.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    serde_json::to_writer(&mut file, value).map_err(|error| error.to_string())?;
    file.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    file.persist(path)
        .map_err(|error| error.error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    #[test]
    fn relic_depletion_uses_observed_totals_and_retains_them_across_boundaries() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("inventory.json");
        let path = directory.path().join("stats.json");
        let now = Local.with_ymd_and_hms(2026, 12, 6, 12, 0, 0).unwrap();
        let observe = |recorder: &mut Recorder, offset, account: char, keys: Option<Value>| {
            let mut snapshot = json!({"MiscItems":[], "AccountId":account.to_string().repeat(24)});
            if let Some(keys) = keys {
                snapshot["LevelKeys"] = keys;
            }
            fs::write(&source, serde_json::to_vec(&snapshot).unwrap()).unwrap();
            let time = now + chrono::Duration::days(1) + chrono::Duration::seconds(offset);
            fs::OpenOptions::new()
                .write(true)
                .open(&source)
                .unwrap()
                .set_modified(time.into())
                .unwrap();
            let accepted = Inventory::load(&source, None).unwrap().unwrap();
            recorder.accept_at(&accepted, time);
        };
        let relic = "/Lotus/Types/Game/Projections/T1VoidProjectionABronze";
        let vault = "/Lotus/Types/Game/Projections/T4VanguardVaultABronze";
        let keys = |count, vault_count| {
            Some(json!([
                {"ItemType":relic,"ItemCount":count},
                {"ItemType":vault,"ItemCount":vault_count},
                {"ItemType":"/Lotus/Types/Keys/DojoKey","ItemCount":100}
            ]))
        };
        let counter =
            |recorder: &Recorder| recorder.history().entries.last().unwrap().relics_opened;
        let mut recorder = Recorder::new(path.clone());
        observe(&mut recorder, 0, 'a', None);
        assert_eq!(counter(&recorder), None);
        observe(&mut recorder, 1, 'a', keys(8, 2));
        assert_eq!(counter(&recorder), Some(0));
        fs::write(
            &source,
            serde_json::to_vec(&json!({
                "LevelKeys":[{"ItemType":relic,"ItemCount":"unknown"}]
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(Inventory::load(&source, None).is_err());
        observe(&mut recorder, 2, 'a', keys(6, 2));
        observe(&mut recorder, 3, 'a', None);
        observe(&mut recorder, 4, 'a', keys(10, 0));
        observe(&mut recorder, 5, 'a', keys(9, 0));
        observe(&mut recorder, 5, 'a', keys(1, 0));
        assert_eq!(counter(&recorder), Some(3));
        observe(&mut recorder, 6, 'a', Some(json!([])));
        assert_eq!(counter(&recorder), Some(12));
        observe(&mut recorder, 7, 'a', keys(7, 0));
        observe(&mut recorder, 8, 'b', keys(3, 0));
        recorder.reset_source();
        observe(&mut recorder, 9, 'b', keys(2, 0));
        assert_eq!(counter(&recorder), Some(12));
        let mut restarted = Recorder::new(path);
        observe(&mut restarted, 10, 'b', keys(5, 0));
        observe(&mut restarted, 11, 'b', keys(4, 0));
        assert_eq!(counter(&restarted), Some(13));
        observe(&mut restarted, 86_411, 'b', keys(2, 0));
        assert_eq!(counter(&restarted), Some(0));
        assert_eq!(restarted.history().entries[0].relics_opened, Some(13));
    }

    #[test]
    fn switching_inventory_files_reanchors_the_daily_gain() {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("first.json");
        let second = directory.path().join("second.json");
        use chrono::TimeZone;
        let clock = Local.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).single().unwrap();
        let mut recorder = Recorder::new(directory.path().join("stats.json"));
        let mut observe = |path: &Path, credits, minute| {
            fs::write(path, format!(r#"{{"MiscItems":[],"RegularCredits":{credits}}}"#))
                .unwrap();
            let mtime: std::time::SystemTime =
                (clock - chrono::Duration::minutes(minute)).into();
            let file = fs::OpenOptions::new().write(true).open(path).unwrap();
            file.set_times(fs::FileTimes::new().set_modified(mtime)).unwrap();
            let inventory = Inventory::load(path, None).unwrap().unwrap();
            recorder.accept_at(&inventory, clock);
        };
        observe(&first, 10, 4);
        observe(&first, 12, 3);
        observe(&second, 100, 2);
        observe(&second, 103, 1);
        let history = recorder.history();
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.entries[0].date, "2026-12-08");
        assert_eq!(history.entries[0].resources["credits"].delta, 5);
    }

    #[test]
    fn persists_nonzero_decreases_and_reanchors_after_restart_or_source_switch() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("stats.json");
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let mut recorder = Recorder::new(path.clone());
        let credit = |amount| json!({"RegularCredits":amount});
        let delta = |recorder: &Recorder| recorder.history().entries[0].resources["credits"].delta;
        recorder.record(today, 1, &credit(100), None).unwrap();
        recorder.record(today, 2, &credit(125), None).unwrap();
        recorder
            .record(today, 3, &json!({"MiscItems":[]}), None)
            .unwrap();
        recorder.record(today, 4, &credit(110), None).unwrap();
        assert_eq!(delta(&recorder), 10);
        assert!(!recorder.record(today, 4, &credit(0), None).unwrap());
        assert_eq!(delta(&recorder), 10);

        let mut restarted = Recorder::new(path);
        restarted.record(today, 2, &credit(70), None).unwrap();
        assert_eq!(delta(&restarted), 10);
        restarted.record(today, 5, &credit(150), None).unwrap();
        assert_eq!(delta(&restarted), 10);
        restarted.record(today, 6, &credit(155), None).unwrap();
        assert_eq!(delta(&restarted), 15);
        restarted.reset_source();
        restarted.record(today, 7, &credit(1_000), None).unwrap();
        restarted.record(today, 8, &credit(900), None).unwrap();
        assert_eq!(delta(&restarted), -85);
        restarted
            .record(today.succ_opt().unwrap(), 9, &credit(800), None)
            .unwrap();
        let history = restarted.history();
        assert_eq!(history.entries.len(), 2);
        assert_eq!(history.entries[1].resources["credits"].delta, 0);
    }

    #[test]
    fn a_partial_snapshot_does_not_replace_previously_observed_materials() {
        let directory = tempfile::tempdir().unwrap();
        let mut recorder = Recorder::new(directory.path().join("stats.json"));
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        recorder
            .record(
                day,
                1,
                &json!({"MiscItems":[
                    {"ItemType":"/Lotus/Types/Items/MiscItems/PrimeBucks","ItemCount":10}
                ]}),
                None,
            )
            .unwrap();
        recorder
            .record(day, 2, &json!({"RegularCredits":0}), None)
            .unwrap();
        let history = recorder.history();
        assert_eq!(history.entries[0].resources["ducats"].balance, Some(10));
        assert_eq!(history.entries[0].resources["credits"].balance, Some(0));
        recorder
            .record(day, 3, &json!({"MiscItems":[]}), None)
            .unwrap();
        assert_eq!(recorder.history().entries[0].resources["ducats"].delta, -10);
    }

    #[test]
    fn a_new_account_in_the_same_source_cannot_create_a_delta_or_store_its_id() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("stats.json");
        let mut recorder = Recorder::new(path.clone());
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let first = "a".repeat(24);
        let second = "b".repeat(24);
        recorder
            .record(
                day,
                1,
                &json!({"RegularCredits":100,"AccountId":first}),
                None,
            )
            .unwrap();
        recorder
            .record(
                day,
                2,
                &json!({"RegularCredits":200,"AccountId":{"$oid":second}}),
                None,
            )
            .unwrap();
        recorder
            .record(
                day,
                3,
                &json!({"RegularCredits":203,"AccountId":{"$oid":second}}),
                None,
            )
            .unwrap();
        assert_eq!(recorder.history().entries[0].resources["credits"].delta, 3);
        let contents = fs::read_to_string(path).unwrap();
        assert!(!contents.contains(&first) && !contents.contains(&second));
    }

    #[test]
    fn an_accepted_but_old_file_cannot_create_a_play_day() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("inventory.json");
        fs::write(&source, br#"{"MiscItems":[],"RegularCredits":100}"#).unwrap();
        let inventory = Inventory::load(&source, None).unwrap().unwrap();
        let mut recorder = Recorder::new(directory.path().join("stats.json"));
        let modified = DateTime::<Local>::from(inventory.modified().unwrap());
        recorder.accept_at(&inventory, modified + chrono::Duration::days(2));
        assert!(recorder.history().entries.is_empty());
        recorder.accept_at(&inventory, modified);
        assert_eq!(recorder.history().entries[0].days_played, 1);
    }
}
