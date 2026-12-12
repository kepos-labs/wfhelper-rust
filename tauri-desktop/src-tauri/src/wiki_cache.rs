//! Cache the upstream document, not the bundled quest and Dojo additions.
//! WikiCatalog is protected by the command's mutex, including during refresh.
use super::{relic_tables, RelicTables};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use wfhelper_rust::drops::{self, DropKind, DropTable};

const INFO: &str = "https://drops.warframestat.us/data/info.json";
const ALL: &str = "https://drops.warframestat.us/data/all.json";
const CACHE: &str = "wiki-drops-v1.cache";
const LIMIT: u64 = 32 * 1024 * 1024;
const TTL: u64 = 12 * 3600;
const RETRY: u64 = 300;

pub(super) struct Snapshot {
    pub table: DropTable,
    pub relics: RelicTables,
    pub checked_at: Option<u64>,
    pub stale: bool,
    version: String,
    counts: [usize; 4],
}

impl Snapshot {
    fn parse(bytes: &[u8], version: String, now: u64) -> Result<Self, String> {
        let json: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let mut table = drops::parse(&json)?;
        if table.rows.is_empty() {
            return Err("Tables de butin vides.".into());
        }
        let relics = relic_tables(&json);
        let mut counts = [0; 4];
        counts[3] = relics.values().map(|grades| grades.len()).sum();
        for row in &table.rows {
            match row.kind {
                DropKind::Mission => counts[0] += 1,
                DropKind::Enemy => counts[1] += 1,
                DropKind::Relic => counts[2] += 1,
                _ => {}
            }
        }
        drops::add_bundled_sources(&mut table)?;
        let stale = counts.contains(&0);
        Ok(Self {
            table,
            relics,
            version,
            counts,
            checked_at: (!stale).then_some(now),
            stale,
        })
    }

    fn accepts(&self, next: &Self) -> bool {
        !next.stale
            && self
                .counts
                .iter()
                .zip(next.counts)
                .all(|(old, new)| new * 100 >= old * 90)
    }
}

#[derive(Default)]
pub(crate) struct WikiCatalog {
    current: Option<Snapshot>,
    failed_at: Option<u64>,
}

fn recent(last: Option<u64>, now: u64, interval: u64) -> bool {
    last.and_then(|ts| now.checked_sub(ts))
        .is_some_and(|age| age < interval)
}

impl WikiCatalog {
    pub(super) fn get(&mut self, dir: Option<&Path>, reload: bool) -> Result<&Snapshot, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        self.get_with(dir, reload, now, crate::fetch_bytes)
    }

    fn get_with(
        &mut self,
        dir: Option<&Path>,
        reload: bool,
        now: u64,
        fetch: impl Fn(&str, u64) -> Result<Vec<u8>, String>,
    ) -> Result<&Snapshot, String> {
        let path = dir.map(|d| d.join(CACHE));
        if self.current.is_none() {
            self.current = path.as_deref().and_then(read);
        }
        let fresh = self
            .current
            .as_ref()
            .is_some_and(|s| !s.stale && recent(s.checked_at, now, TTL));
        if reload || !(fresh || recent(self.failed_at, now, RETRY)) {
            let result = self.refresh(path.as_deref(), now, fetch);
            self.failed_at = None;
            if let Err(reason) = result {
                self.failed_at = Some(now);
                if let Some(previous) = &mut self.current {
                    previous.stale = true;
                } else {
                    return Err(reason);
                }
            }
        }
        self.current
            .as_ref()
            .ok_or_else(|| "Tables de butin indisponibles. Réessayez avec Actualiser.".into())
    }

    fn refresh(
        &mut self,
        path: Option<&Path>,
        now: u64,
        fetch: impl Fn(&str, u64) -> Result<Vec<u8>, String>,
    ) -> Result<(), String> {
        // Electron's info hash identifies a release, not an integrity guarantee.
        let version = fetch(INFO, 16 * 1024)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|info| {
                info["hash"]
                    .as_str()
                    .filter(|v| v.len() <= 128 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        if let Some(old) = &mut self.current {
            if !version.is_empty() && old.version == version && old.checked_at.is_some() {
                old.stale = false;
                old.checked_at = Some(now);
                return Ok(());
            }
        }
        let bytes = fetch(ALL, LIMIT)?;
        let next = Snapshot::parse(&bytes, version, now)?;
        // A partial upstream response is usable for first-run queries only.
        if next.stale {
            if self.current.is_none() {
                self.current = Some(next);
            }
            return Err("Tables de butin incomplètes.".into());
        }
        if self
            .current
            .as_ref()
            .is_some_and(|old| old.checked_at.is_some() && !old.accepts(&next))
        {
            return Err("Recul anormal des tables de butin.".into());
        }
        if let Some(path) = path {
            // A read-only profile can still use verified data in memory.
            let _ = persist(path, &next.version, now, &bytes);
        }
        self.current = Some(next);
        Ok(())
    }
}

fn persist(path: &Path, version: &str, now: u64, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let header = format!("{now} {version}\n");
    let digest = Sha256::new()
        .chain_update(header.as_bytes())
        .chain_update(bytes)
        .finalize();
    tmp.write_all(&digest)?;
    tmp.write_all(header.as_bytes())?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

fn read(path: &Path) -> Option<Snapshot> {
    let mut file = File::open(path).ok()?;
    let mut digest = [0; 32];
    file.read_exact(&mut digest).ok()?;
    let mut raw = Vec::new();
    file.take(LIMIT + 160).read_to_end(&mut raw).ok()?;
    if raw.len() as u64 >= LIMIT + 160 || Sha256::digest(&raw).as_slice() != digest {
        return None;
    }
    let split = raw.iter().position(|b| *b == b'\n')?;
    let (time, version) = std::str::from_utf8(&raw[..split]).ok()?.split_once(' ')?;
    let snapshot =
        Snapshot::parse(&raw[split + 1..], version.to_owned(), time.parse().ok()?).ok()?;
    (!snapshot.stale).then_some(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wfhelper_rust::drops::SearchMode;

    fn fixture() -> Value {
        json!({
            "missionRewards":{"Earth":{"Node":{"rewards":[{"itemName":"Rubedo","chance":25}]}}},
            "modLocations":[{"modName":"Serration","enemies":[{"enemyName":"Grineer","chance":2}]}],
            "relics":[{"tier":"Lith","relicName":"A1","state":"Intact","rewards":[{"itemName":"Forma Blueprint","chance":25}]}]
        })
    }

    fn seed(dir: &Path) -> WikiCatalog {
        let mut cache = WikiCatalog::default();
        cache
            .get_with(Some(dir), false, 1, |url, _| {
                Ok(if url == INFO {
                    br#"{"hash":"abcd"}"#.to_vec()
                } else {
                    fixture().to_string().into_bytes()
                })
            })
            .unwrap();
        cache
    }

    #[test]
    fn reopens_offline_revalidates_hash_and_does_not_replace_complete_tables_with_partial_data() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Some(dir.path());
        seed(dir.path());
        let mut cache = WikiCatalog::default();
        let first = cache
            .get_with(folder, false, 5, |_, _| panic!("fresh cache"))
            .unwrap();
        assert_eq!(first.table.detail("Rubedo", SearchMode::Item).total, 1);
        assert!(first.relics.contains_key("lith a1 relic"));
        let verified = cache
            .get_with(folder, false, TTL + 1, |url, _| {
                assert_eq!(url, INFO);
                Ok(br#"{"hash":"abcd"}"#.to_vec())
            })
            .unwrap();
        assert_eq!(verified.checked_at, Some(TTL + 1));
        let mut partial = fixture();
        partial["relics"] = json!([]);
        let old = cache
            .get_with(folder, true, TTL + 2, |url, _| {
                Ok(if url == INFO {
                    br#"{"hash":"ffff"}"#.to_vec()
                } else {
                    partial.to_string().into_bytes()
                })
            })
            .unwrap();
        assert!(old.stale);
        assert_eq!(old.checked_at, Some(TTL + 1));
        assert!(
            cache
                .get_with(folder, false, TTL + 3, |_, _| panic!("retry too early"))
                .unwrap()
                .stale
        );
        let mut restarted = WikiCatalog::default();
        let recovered = restarted
            .get_with(folder, false, TTL * 3, |_, _| Err("offline".into()))
            .unwrap();
        assert!(recovered.stale);
        assert_eq!(
            recovered.table.detail("Serration", SearchMode::Item).total,
            1
        );
        assert_eq!(
            recovered
                .table
                .detail("Yareli Chassis Blueprint", SearchMode::Item)
                .total,
            1
        );
        assert!(recovered.relics.contains_key("lith a1 relic"));
    }

    #[test]
    fn corruption_cannot_become_a_fresh_cache_and_updated_rows_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CACHE);
        seed(dir.path());
        let mut bytes = fs::read(&path).unwrap();
        let pos = bytes.windows(6).position(|w| w == b"Rubedo").unwrap();
        bytes[pos] = b'X';
        fs::write(&path, bytes).unwrap();
        let mut cache = WikiCatalog::default();
        assert!(cache
            .get_with(Some(dir.path()), false, 2, |_, _| Err("offline".into()))
            .is_err());
        let mut updated = fixture();
        updated["missionRewards"]["Earth"]["Node"]["rewards"][0]["itemName"] = json!("Alloy Plate");
        cache
            .get_with(Some(dir.path()), true, 3, |url, _| {
                if url == INFO {
                    return Err("no hash".into());
                }
                Ok(updated.to_string().into_bytes())
            })
            .unwrap();
        assert_eq!(
            read(&path)
                .unwrap()
                .table
                .detail("Alloy Plate", SearchMode::Item)
                .total,
            1
        );
    }
}
