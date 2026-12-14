//! Read-only signals from Warframe's local journal.
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const HEADER_BYTES: u64 = 16 * 1024;
const MAX_APPEND_BYTES: u64 = 64 * 1024;
const MAX_LINE_BYTES: usize = 4096;
const CHECKPOINT_BYTES: u64 = 96;
const MAX_AGE_MS: i64 = 20_000;
const UTC_MARKER: &str = "Sys [Diag]: Current time:";
const PICKER_SETTLE_MS: i64 = 300;
const PICKER_ENTRY_MS: i64 = 800;
const PICKER_COOLDOWN_MS: i64 = 3_000;
const MISSION_TAG_MAX_AGE_MS: i64 = 60_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RewardSignal {
    Candidate,
    Ready,
    Closed,
    PickerOpened(Option<&'static str>),
    PickerClosed,
    LoggedIn,
    MissionEnded,
}

struct PickerSession {
    opens_at: i64,
    announced: bool,
}

pub(crate) struct RewardTail {
    path: PathBuf,
    inventory_only: bool,
    cursor: Option<u64>,
    checkpoint: Vec<u8>,
    partial: Vec<u8>,
    skip_partial: bool,
    utc_offset_ms: Option<i64>,
    active_since_ms: Option<i64>,
    ready: bool,
    picker: Option<PickerSession>,
    picker_closed_at: Option<i64>,
    last_picker_pattern: Option<i64>,
    mission_era: Option<(&'static str, i64)>,
}

impl RewardTail {
    #[cfg(any(windows, test))]
    pub(crate) fn open(path: PathBuf) -> io::Result<Self> {
        let mut tail = Self::new(path, false);
        match File::open(&tail.path) {
            Ok(mut file) => tail.seek_to_end(&mut file)?,
            // The desktop companion can start before the first game session.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        Ok(tail)
    }

    pub(crate) fn for_inventory(path: PathBuf, skip_existing: bool) -> Self {
        let mut tail = Self::new(path, true);
        if skip_existing {
            if let Ok(mut file) = File::open(&tail.path) {
                let _ = tail.seek_to_end(&mut file);
            }
        }
        tail
    }

    fn new(path: PathBuf, inventory_only: bool) -> Self {
        Self {
            path,
            inventory_only,
            cursor: None,
            checkpoint: Vec::new(),
            partial: Vec::new(),
            skip_partial: false,
            utc_offset_ms: None,
            active_since_ms: None,
            ready: false,
            picker: None,
            picker_closed_at: None,
            last_picker_pattern: None,
            mission_era: None,
        }
    }

    fn start_new_file(&mut self, mut file: File) -> io::Result<()> {
        if self.inventory_only {
            self.seek_to_end(&mut file)?;
            // Login may arrive in the first flush of a new game log.
            let start = self.cursor.unwrap_or(0).saturating_sub(MAX_APPEND_BYTES);
            self.checkpoint = read_checkpoint(&mut file, start)?;
            self.cursor = Some(start);
            self.skip_partial = self.checkpoint.last().is_some_and(|byte| *byte != b'\n');
            Ok(())
        } else {
            self.seek_to_end(&mut file)
        }
    }

    fn seek_to_end(&mut self, file: &mut File) -> io::Result<()> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Journal invalide.",
            ));
        }
        let end = metadata.len();
        let mut header = Vec::new();
        (&mut *file)
            .take(end.min(HEADER_BYTES))
            .read_to_end(&mut header)?;
        self.utc_offset_ms = header
            .split_inclusive(|&byte| byte == b'\n')
            .filter_map(|line| line.strip_suffix(b"\n").and_then(stamped_line))
            .find_map(|(uptime, event)| utc_offset(event, uptime));
        self.checkpoint = read_checkpoint(file, end)?;
        self.cursor = Some(end);
        self.partial.clear();
        self.skip_partial = self.checkpoint.last().is_some_and(|byte| *byte != b'\n');
        Ok(())
    }

    pub(crate) fn poll(&mut self, now: SystemTime) -> io::Result<Vec<RewardSignal>> {
        let mut signals = Vec::new();
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.cursor = None;
                self.reset_screens(&mut signals);
                return Ok(signals);
            }
            Err(error) => return Err(error),
        };
        let Some(cursor) = self.cursor else {
            self.start_new_file(file)?;
            return Ok(signals);
        };
        let len = file.metadata()?.len();
        if len < cursor
            || len - cursor > MAX_APPEND_BYTES
            || read_checkpoint(&mut file, cursor)? != self.checkpoint
        {
            self.reset_screens(&mut signals);
            self.start_new_file(file)?;
            return Ok(signals);
        }
        let now_ms = now
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|duration| i64::try_from(duration.as_millis()).ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Horloge indisponible."))?;
        if self
            .active_since_ms
            .is_some_and(|start| now_ms.saturating_sub(start) > MAX_AGE_MS)
        {
            self.close(&mut signals);
        }
        if len == cursor {
            self.publish_picker(now_ms, &mut signals);
            return Ok(signals);
        }
        let end = len;
        // The checkpoint read leaves the file positioned exactly at the stored cursor.
        let mut appended = Vec::new();
        (&mut file).take(end - cursor).read_to_end(&mut appended)?;
        let cursor = cursor + appended.len() as u64;
        self.checkpoint = read_checkpoint(&mut file, cursor)?;
        self.cursor = Some(cursor);
        for byte in appended {
            if byte == b'\n' {
                let mut line = std::mem::take(&mut self.partial);
                if !self.skip_partial {
                    if let Some((uptime, event)) = stamped_line(&line) {
                        self.observe(uptime, event, now_ms, &mut signals);
                    }
                }
                line.clear();
                self.partial = line;
                self.skip_partial = false;
            } else if !self.skip_partial {
                if self.partial.len() < MAX_LINE_BYTES {
                    self.partial.push(byte);
                } else {
                    self.partial.clear();
                    self.skip_partial = true;
                }
            }
        }
        self.publish_picker(now_ms, &mut signals);
        Ok(signals)
    }

    fn close(&mut self, signals: &mut Vec<RewardSignal>) {
        if self.active_since_ms.take().is_some() {
            // Opening then closing within one flush describes an expired screen.
            signals
                .retain(|signal| !matches!(signal, RewardSignal::Candidate | RewardSignal::Ready));
            if !signals.contains(&RewardSignal::Closed) {
                signals.push(RewardSignal::Closed);
            }
        }
        self.ready = false;
    }

    fn close_picker(&mut self, signals: &mut Vec<RewardSignal>) {
        if self.picker.take().is_some_and(|session| session.announced) {
            signals.push(RewardSignal::PickerClosed);
        }
    }

    fn reset_screens(&mut self, signals: &mut Vec<RewardSignal>) {
        self.close(signals);
        self.close_picker(signals);
        self.picker_closed_at = None;
        self.last_picker_pattern = None;
        self.mission_era = None;
    }

    fn publish_picker(&mut self, now: i64, signals: &mut Vec<RewardSignal>) {
        if let Some(session) = self.picker.as_mut().filter(|session| !session.announced) {
            if now.saturating_sub(session.opens_at) > MAX_AGE_MS {
                self.picker = None;
            } else if now >= session.opens_at {
                session.announced = true;
                let era = self
                    .mission_era
                    .filter(|&(_, time)| {
                        (0..=MISSION_TAG_MAX_AGE_MS)
                            .contains(&session.opens_at.saturating_sub(time))
                    })
                    .map(|(era, _)| era);
                signals.push(RewardSignal::PickerOpened(era));
            }
        }
    }

    fn observe(&mut self, uptime: i64, event: &str, now: i64, signals: &mut Vec<RewardSignal>) {
        if event.starts_with(UTC_MARKER) {
            self.reset_screens(signals);
            self.utc_offset_ms = utc_offset(event, uptime);
            return;
        }
        // A complete UTC anchor makes an initial buffered append distinguishable from live lines.
        let Some(time) = self
            .utc_offset_ms
            .and_then(|offset| offset.checked_add(uptime))
        else {
            return;
        };
        let age = now.saturating_sub(time);
        if !(-2_000..=MAX_AGE_MS).contains(&age) {
            return;
        }
        if self.inventory_only {
            let signal = if event.split_once(" [Info]: ").is_some_and(|(_, message)| {
                message
                    .strip_prefix("ThemedMainMenu.lua: ")
                    .unwrap_or(message)
                    .strip_prefix("MainMenu::LoginDone result=true")
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
            }) {
                Some(RewardSignal::LoggedIn)
            } else if event.starts_with("Sys [Info]: EOM missionLocationUnlocked=")
                || event.contains("TopMenu.lua: Abort:")
            {
                Some(RewardSignal::MissionEnded)
            } else {
                None
            };
            if let Some(signal) = signal.filter(|signal| !signals.contains(signal)) {
                signals.push(signal);
            }
            return;
        }
        if event.starts_with("Sys [Info]: EOM missionLocationUnlocked=")
            || event.contains("TopMenu.lua: Abort:")
        {
            self.reset_screens(signals);
            return;
        }
        if let Some(tag) = mission_tag(event) {
            self.mission_era = [
                ("VoidT1", "Lith"),
                ("VoidT2", "Meso"),
                ("VoidT3", "Neo"),
                ("VoidT4", "Axi"),
                ("VoidT5", "Requiem"),
                ("VoidT6", "Omnia"),
            ]
            .into_iter()
            .find_map(|(known, era)| tag.eq_ignore_ascii_case(known).then_some((era, time)));
        }
        match picker_marker(event) {
            Some(PickerMarker::Loaded) => {
                self.last_picker_pattern = Some(time.max(self.last_picker_pattern.unwrap_or(time)));
                if self.picker.is_none()
                    && self.active_since_ms.is_none()
                    && self.picker_closed_at.is_none_or(|closed| time > closed)
                {
                    self.picker = Some(PickerSession {
                        opens_at: time.saturating_add(PICKER_SETTLE_MS),
                        announced: false,
                    });
                }
                return;
            }
            Some(marker @ (PickerMarker::Mapping | PickerMarker::Closed)) => {
                // Input setup fires on entry as well, sometimes once per device.
                if self
                    .picker
                    .as_ref()
                    .is_some_and(|session| {
                        matches!(marker, PickerMarker::Closed)
                            || time.saturating_sub(session.opens_at) >= PICKER_ENTRY_MS
                    })
                {
                    self.picker_closed_at = Some(time);
                    self.close_picker(signals);
                }
                return;
            }
            None => {}
        }
        // The script's initialization is direct screen evidence. The picker
        // cooldown only protects generic reward chatter and preview messages.
        let reward_event = reward_script_event(event);
        if reward_event.is_some_and(|text| text.eq_ignore_ascii_case("Relic rewards initialized")) {
            if self.active_since_ms.is_none() {
                self.close_picker(signals);
                self.active_since_ms = Some(time);
                signals.push(RewardSignal::Candidate);
            }
            return;
        }
        let rewards_loaded = reward_event.is_some_and(|text| text.eq_ignore_ascii_case("Got rewards"));
        if rewards_loaded && self.active_since_ms.is_some() {
            if !self.ready {
                self.ready = true;
                signals.push(RewardSignal::Ready);
            }
            return;
        }
        match parse_marker(event) {
            Some(RewardSignal::Candidate) if self.active_since_ms.is_none() => {
                if self.last_picker_pattern.is_some_and(|pattern| {
                    (0..PICKER_COOLDOWN_MS).contains(&time.saturating_sub(pattern))
                }) {
                    return;
                }
                self.close_picker(signals);
                self.active_since_ms = Some(time);
                signals.push(RewardSignal::Candidate);
            }
            Some(RewardSignal::Ready)
                if !self.ready && self.active_since_ms.is_some_and(|start| start <= time) =>
            {
                self.ready = true;
                signals.push(RewardSignal::Ready);
            }
            Some(RewardSignal::Closed)
                if self.active_since_ms.is_some_and(|start| start <= time) =>
            {
                self.close(signals);
            }
            _ => {}
        }
    }
}

enum PickerMarker {
    Loaded,
    Mapping,
    Closed,
}

fn mission_tag(event: &str) -> Option<&str> {
    let (prefix, rest) = event.split_once("activeMissionTag")?;
    if prefix
        .chars()
        .next_back()
        .is_some_and(|last| !last.is_whitespace() && last != '"')
    {
        return None;
    }
    let rest = rest.strip_prefix('"').unwrap_or(rest).trim_start();
    let rest = rest.strip_prefix(['=', ':'])?.trim_start();
    let tag = rest
        .strip_prefix('"')
        .unwrap_or(rest)
        .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .next()?;
    (!tag.is_empty()).then_some(tag)
}

fn picker_marker(event: &str) -> Option<PickerMarker> {
    let (target, message) = event.split_once(" [Info]: ")?;
    let message = message.trim();
    let word_prefix = |text: &str, prefix: &str| {
        text.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
            && !text
                .as_bytes()
                .get(prefix.len())
                .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
    };
    if matches!(target, "Input" | "Sys" | "Script" | "Game")
        && word_prefix(message, "initmapping for all devices with bindings")
    {
        return Some(PickerMarker::Mapping);
    }
    if !matches!(target, "Sys" | "Script" | "Game") {
        return None;
    }
    let (script, method) = message.split_once(':')?;
    let (script, extension) = script.rsplit_once('.')?;
    let is_projection = script.eq_ignore_ascii_case("themedprojectionmanager")
        || script.get(..10).is_some_and(|head| {
            head.eq_ignore_ascii_case("projection")
                && script[10..]
                    .bytes()
                    .all(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        });
    if !extension.eq_ignore_ascii_case("lua") || !is_projection {
        return None;
    }
    let method = method.trim();
    if method.eq_ignore_ascii_case("We got all the votes so we can close now!") {
        return Some(PickerMarker::Closed);
    }
    ["loadingcompleteend", "populateinventorygrid"]
        .iter()
        .any(|method_name| word_prefix(method, method_name))
        .then_some(PickerMarker::Loaded)
}

fn read_checkpoint(file: &mut File, cursor: u64) -> io::Result<Vec<u8>> {
    let length = cursor.min(CHECKPOINT_BYTES);
    file.seek(SeekFrom::Start(cursor - length))?;
    let mut bytes = vec![0; length as usize];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn stamped_line(line: &[u8]) -> Option<(i64, &str)> {
    let text = std::str::from_utf8(line).ok()?.trim_end_matches('\r');
    let (stamp, event) = text.trim_start_matches('\u{feff}').split_once(' ')?;
    let (seconds, millis) = stamp.split_once('.')?;
    if seconds.is_empty()
        || millis.len() != 3
        || !stamp.bytes().all(|c| c == b'.' || c.is_ascii_digit())
    {
        return None;
    }
    let uptime = seconds
        .parse::<i64>()
        .ok()?
        .checked_mul(1000)?
        .checked_add(millis.parse().ok()?)?;
    Some((uptime, event))
}

fn utc_offset(event: &str, uptime: i64) -> Option<i64> {
    let (_, stamp) = event.strip_prefix(UTC_MARKER)?.split_once("[UTC: ")?;
    let mut fields = stamp.strip_suffix(']')?.split_whitespace();
    fields.next()?; // Weekday.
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
    if fields.next().is_some() {
        return None;
    }
    let date = format!("{year:04}-{month:02}-{day:02}T{clock}Z");
    wfhelper_rust::foundry::iso_timestamp_ms(&date)?.checked_sub(uptime)
}

// Allow formatting differences between builds, without matching chat or
// unrelated scripts which happen to mention a reward.
fn reward_script_event(event: &str) -> Option<&str> {
    let (channel, rest) = event.split_once(':')?;
    if !channel.eq_ignore_ascii_case("Script [Info]") { return None; }
    let (script, message) = rest.split_once(':')?;
    let script = script.trim().rsplit('/').next()?;
    if !script.eq_ignore_ascii_case("ProjectionRewardChoice.lua")
        && !script.eq_ignore_ascii_case("ProjectionRewardChoice") {
        return None;
    }
    Some(message.trim().trim_end_matches(['.', '!']))
}

fn parse_marker(event: &str) -> Option<RewardSignal> {
    if reward_script_event(event).is_some_and(|text| text.eq_ignore_ascii_case("Relic reward screen shut down")) {
        return Some(RewardSignal::Closed);
    }
    let (target, message) = event.split_once(" [Info]: ")?;
    if !matches!(target, "Sys" | "Script" | "Game") {
        return None;
    }
    let message = message.trim().to_ascii_lowercase();
    let reward_choice_message = message
        .strip_prefix("projectionrewardchoice.lua:")
        .map(str::trim_start);
    let candidate_message = reward_choice_message.unwrap_or(&message);
    if ["pause countdown done", "got rewards"]
        .iter()
        .any(|marker| {
            candidate_message
                .strip_prefix(marker)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with(['.', '!', ',', ':', '(']))
        })
    {
        return Some(RewardSignal::Candidate);
    }
    let script_message = reward_choice_message?;
    if script_message.starts_with("missing icon data!") {
        Some(RewardSignal::Ready)
    } else if script_message.trim_end_matches(['.', '!']) == "relic reward screen shut down" {
        Some(RewardSignal::Closed)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write, path::Path, time::Duration};

    const HEADER: &str =
        "0.000 Sys [Diag]: Current time: Sun Dec 06 09:00:00 2026 [UTC: Sun Dec 06 08:00:00 2026]\n";

    fn at(uptime_secs: u64) -> SystemTime {
        let epoch_ms = wfhelper_rust::foundry::iso_timestamp_ms("2026-12-06T08:00:00Z").unwrap();
        UNIX_EPOCH + Duration::from_millis(epoch_ms as u64) + Duration::from_secs(uptime_secs)
    }

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "wfhelper-reward-tail-{}-{nonce}.log",
                std::process::id()
            ));
            let mut file = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)
                .unwrap();
            file.write_all(HEADER.as_bytes()).unwrap();
            Self(path)
        }

        fn append(&self, value: &str) {
            fs::OpenOptions::new()
                .append(true)
                .open(&self.0)
                .unwrap()
                .write_all(value.as_bytes())
                .unwrap();
        }

        fn tail(&self) -> RewardTail {
            RewardTail::open(self.0.clone()).unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _: io::Result<()> = fs::remove_file(Path::new(&self.0));
        }
    }

    #[test]
    fn watcher_started_before_game_reads_new_reward_events() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("EE.log");
        let mut tail = RewardTail::open(path.clone()).unwrap();
        assert!(tail.poll(at(49)).unwrap().is_empty());
        fs::write(&path, HEADER).unwrap();
        assert!(tail.poll(at(50)).unwrap().is_empty());
        let file = Fixture(path);
        file.append("51.000 Script [Info]: ProjectionRewardChoice.lua: Relic rewards initialized\n");
        assert_eq!(tail.poll(at(52)).unwrap(), vec![RewardSignal::Candidate]);
    }

    #[test]
    fn inventory_tail_ignores_old_lines_and_incomplete_or_failed_logins() {
        let file = Fixture::new();
        file.append("48.000 Script [Info]: ThemedMainMenu.lua: MainMenu::LoginDone result=true\n");
        let mut tail = RewardTail::for_inventory(file.0.clone(), true);
        assert!(tail.poll(at(49)).unwrap().is_empty());
        file.append("50.000 Script [Info]: ThemedMainMenu.lua: MainMenu::LoginDone result=false\n");
        file.append("50.100 Script [Info]: ThemedMainMenu.lua: MainMenu::LoginDone result=tr");
        assert!(tail.poll(at(51)).unwrap().is_empty());
        file.append("ue\n51.200 Script [Info]: ThemedProjectionManager.lua: PopulateInventoryGrid\n");
        assert_eq!(tail.poll(at(52)).unwrap(), vec![RewardSignal::LoggedIn]);
        assert!(tail.poll(at(53)).unwrap().is_empty());
        file.append("54.000 Sys [Info]: EOM missionLocationUnlocked=fixture\n");
        file.append("55.000 Script [Info]: TopMenu.lua: Abort: fixture\n");
        assert_eq!(tail.poll(at(56)).unwrap(), vec![RewardSignal::MissionEnded]);
    }

    #[test]
    fn inventory_tail_reads_the_first_flush_when_the_game_creates_its_log() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("EE.log");
        let mut tail = RewardTail::for_inventory(path.clone(), true);
        assert!(tail.poll(at(0)).unwrap().is_empty());
        fs::write(&path, format!(
            "{HEADER}16.880 Script [Info]: ThemedMainMenu.lua: MainMenu::LoginDone result=true\n"
        )).unwrap();
        let now = at(17);
        assert!(tail.poll(now).unwrap().is_empty());
        assert_eq!(tail.poll(now).unwrap(), vec![RewardSignal::LoggedIn]);
        assert!(tail.poll(now).unwrap().is_empty());
    }

    #[test]
    fn alternate_script_format_keeps_lifecycle_and_ignores_unrelated_text() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append(concat!(
            "50.000 Chat [Info]: ProjectionRewardChoice: Relic rewards initialized\n",
            "50.100 Script [Info]: OtherProjectionRewardChoice: Relic rewards initialized\n",
        ));
        assert!(tail.poll(at(51)).unwrap().is_empty());
        file.append("51.100 Script [Info]: /Lotus/Interface/ProjectionRewardChoice:  Relic rewards initialized.\n");
        assert_eq!(tail.poll(at(52)).unwrap(), [RewardSignal::Candidate]);
        file.append("52.100 Script [Info]: ProjectionRewardChoice: Got rewards!\n");
        assert_eq!(tail.poll(at(53)).unwrap(), [RewardSignal::Ready]);
        file.append("53.100 Script [Info]: ProjectionRewardChoice: Relic reward screen shut down.\n");
        assert_eq!(tail.poll(at(54)).unwrap(), [RewardSignal::Closed]);
    }

    #[test]
    fn mission_exit_invalidates_suspended_screens_without_a_shutdown_line() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append("50.000 Script [Info]: ThemedProjectionManager.lua: PopulateInventoryGrid\n");
        assert_eq!(tail.poll(at(51)).unwrap(), [RewardSignal::PickerOpened(None)]);
        file.append("52.000 Script [Info]: TopMenu.lua: Abort: true\n");
        assert_eq!(tail.poll(at(52)).unwrap(), [RewardSignal::PickerClosed]);
        file.append("55.000 Script [Info]: ProjectionRewardChoice.lua: Relic rewards initialized\n");
        assert_eq!(tail.poll(at(55)).unwrap(), [RewardSignal::Candidate]);
        file.append("57.000 Sys [Info]: EOM missionLocationUnlocked=true\n");
        assert_eq!(tail.poll(at(57)).unwrap(), [RewardSignal::Closed]);
    }

    #[test]
    fn initialized_reward_screen_opens_even_after_a_picker_and_closes_once() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append("50.000 Script [Info]: ThemedProjectionManager.lua: PopulateInventoryGrid\n");
        assert_eq!(tail.poll(at(51)).unwrap(), [RewardSignal::PickerOpened(None)]);
        file.append(concat!(
            "51.200 Sys [Info]: VoidProjections: OpenVoidProjectionRewardScreen - PostMigration: 0\n",
            "51.210 Sys [Info]: Created /Lotus/Interface/ProjectionRewardChoice.swf\n",
            "51.214 Script [Info]: ProjectionRewardChoice.lua: Relic rewards initialized\n",
        ));
        assert_eq!(tail.poll(at(52)).unwrap(), [RewardSignal::PickerClosed, RewardSignal::Candidate]);
        file.append("52.200 Script [Info]: ProjectionRewardChoice.lua: Got rewards\n");
        assert_eq!(tail.poll(at(53)).unwrap(), [RewardSignal::Ready]);
        file.append("60.000 Script [Info]: ProjectionRewardChoice.lua: Relic reward screen shut down\n");
        assert_eq!(tail.poll(at(60)).unwrap(), [RewardSignal::Closed]);
    }

    #[test]
    fn initialized_reward_screen_does_not_capture_after_a_buffered_close() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append(concat!(
            "50.000 Script [Info]: ProjectionRewardChoice.lua: Relic rewards initialized\n",
            "50.342 Script [Info]: ProjectionRewardChoice.lua: Got rewards\n",
            "50.343 Script [Info]: ProjectionRewardChoice.lua: Missing icon data!\n",
            "65.345 Script [Info]: ProjectionRewardChoice.lua: Relic reward screen shut down\n",
        ));
        assert_eq!(tail.poll(at(66)).unwrap(), [RewardSignal::Closed]);
    }

    #[test]
    fn reads_reward_choice_messages_from_a_live_survival_fissure() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append(concat!(
            "72.000 Script [Info]: ProjectionRewardChoice.lua: Pause countdown done\n",
            "72.232 Script [Info]: ProjectionRewardChoice.lua: Got rewards\n",
            "72.232 Script [Info]: ProjectionRewardChoice.lua: Missing icon data!\n",
        ));
        assert_eq!(
            tail.poll(at(73)).unwrap(),
            [RewardSignal::Candidate, RewardSignal::Ready]
        );
        file.append(
            "80.236 Script [Info]: ProjectionRewardChoice.lua: Relic reward screen shut down\n",
        );
        assert_eq!(tail.poll(at(81)).unwrap(), [RewardSignal::Closed]);
    }

    #[test]
    fn only_reads_fresh_complete_lines_and_preserves_a_single_screen() {
        let file = Fixture::new();
        file.append("25.000 Sys [Info]: Got rewards\n40.000 Sys [Info]: Got rewards");
        let mut tail = file.tail();
        file.append("\n45.000 Sys [Info]: Pause countdown done\n");
        assert!(tail.poll(at(70)).unwrap().is_empty());
        file.append(
            "71.000 Script [Info]: ChatRedux.lua: Got rewards\n72.000 Sys [Info]: Pause countdown",
        );
        assert!(tail.poll(at(72)).unwrap().is_empty());
        file.append(" done\r\n73.000 Game [Info]: Got rewards, count=2\n74.000 Script [Info]: ProjectionRewardChoice.lua: Missing icon data! example\n");
        assert_eq!(
            tail.poll(at(74)).unwrap(),
            [RewardSignal::Candidate, RewardSignal::Ready]
        );
        file.append(
            "75.000 Script [Info]: ProjectionRewardChoice.lua: Missing icon data! example\n",
        );
        assert!(tail.poll(at(75)).unwrap().is_empty());
        file.append(
            "76.000 Script [Info]: ProjectionRewardChoice.lua: Relic reward screen shut down\n",
        );
        assert_eq!(tail.poll(at(76)).unwrap(), [RewardSignal::Closed]);
    }

    #[test]
    fn coalesces_buffered_closures_and_resets_at_replacement_eof() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append("20.000 Sys [Info]: Got rewards\n21.000 Script [Info]: ProjectionRewardChoice.lua: Relic reward screen shut down\n");
        assert_eq!(tail.poll(at(21)).unwrap(), [RewardSignal::Closed]);
        file.append("22.000 Sys [Info]: Got rewards\n");
        assert_eq!(tail.poll(at(22)).unwrap(), [RewardSignal::Candidate]);
        let replacement = format!("{HEADER}{}.000 Sys [Info]: Got rewards\n", 23);
        fs::write(&file.0, replacement).unwrap();
        assert_eq!(tail.poll(at(23)).unwrap(), [RewardSignal::Closed]);
        assert!(tail.poll(at(24)).unwrap().is_empty());
        file.append("25.000 Sys [Info]: Got rewards\n");
        assert_eq!(tail.poll(at(25)).unwrap(), [RewardSignal::Candidate]);
        assert_eq!(tail.poll(at(46)).unwrap(), [RewardSignal::Closed]);
    }

    #[test]
    fn picker_closes_on_live_vote_or_input_transition() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append(concat!(
            "50.000 Script [Info]: ThemedProjectionManager.lua: PopulateInventoryGrid\n",
            "50.007 Input [Info]: InitMapping for all devices with bindings /Configs/EE.cfg/LotusWindows_KeyBindings and filter /EE/Types/Input/MenuInputFilter\n",
        ));
        assert_eq!(tail.poll(at(51)).unwrap(), [RewardSignal::PickerOpened(None)]);
        file.append("51.050 Script [Info]: ThemedProjectionManager.lua: We got all the votes so we can close now!\n");
        assert_eq!(tail.poll(at(52)).unwrap(), [RewardSignal::PickerClosed]);
        file.append("53.000 Script [Info]: ThemedProjectionManager.lua: LoadingCompleteEnd\n");
        assert_eq!(tail.poll(at(54)).unwrap(), [RewardSignal::PickerOpened(None)]);
        file.append("55.000 Input [Info]: InitMapping for all devices with bindings /Configs/EE.cfg/LotusWindows_KeyBindings and filter /Lotus/Types/Player/TennoShipInputFilter\n");
        assert_eq!(tail.poll(at(55)).unwrap(), [RewardSignal::PickerClosed]);
    }

    #[test]
    fn picker_ignores_entry_mappings_and_closes_once_on_exit() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append("128.401 Script [Info]: ThemedProjectionManager.lua: LoadingCompleteEnd\n");
        assert!(tail
            .poll(at(128) + Duration::from_millis(700))
            .unwrap()
            .is_empty());
        file.append("128.701 Script [Info]: ProjectionManager.lua: PopulateInventoryGrid\n129.100 Sys [Info]: InitMapping for all devices with bindings\n129.103 Sys [Info]: InitMapping for all devices with bindings\n");
        assert_eq!(
            tail.poll(at(129) + Duration::from_millis(300)).unwrap(),
            [RewardSignal::PickerOpened(None)]
        );
        file.append("129.501 Sys [Info]: InitMapping for all devices with bindings\n129.504 Sys [Info]: InitMapping for all devices with bindings\n");
        assert_eq!(tail.poll(at(130)).unwrap(), [RewardSignal::PickerClosed]);
        assert!(tail.poll(at(131)).unwrap().is_empty());
    }

    #[test]
    fn picker_preview_does_not_consume_the_next_real_reward() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append("50.000 Script [Info]: Projection_Foo.lua: PopulateInventoryGrid\n51.000 Sys [Info]: Got rewards\n51.010 Script [Info]: ProjectionRewardChoice.lua: Missing icon data! example\n");
        assert_eq!(
            tail.poll(at(51) + Duration::from_millis(100)).unwrap(),
            [RewardSignal::PickerOpened(None)]
        );
        file.append("54.000 Sys [Info]: Pause countdown done\n54.010 Script [Info]: ProjectionRewardChoice.lua: Missing icon data! example\n");
        assert_eq!(
            tail.poll(at(55)).unwrap(),
            [
                RewardSignal::PickerClosed,
                RewardSignal::Candidate,
                RewardSignal::Ready
            ]
        );
    }

    #[test]
    fn picker_is_never_shown_for_an_already_closed_or_replaced_session() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append("50.000 Script [Info]: ChatRedux.lua: ProjectionManager.lua: LoadingCompleteEnd\n51.000 Script [Info]: ProjectionManager.lua: LoadingCompleteEndTest\n");
        assert!(tail.poll(at(52)).unwrap().is_empty());
        file.append("52.000 Script [Info]: ProjectionManager.lua: LoadingCompleteEnd\n54.000 Sys [Info]: InitMapping for all devices with bindings\n");
        assert!(tail.poll(at(55)).unwrap().is_empty());
        file.append("56.000 Script [Info]: ProjectionManager.lua: LoadingCompleteEnd\n");
        assert_eq!(
            tail.poll(at(57)).unwrap(),
            [RewardSignal::PickerOpened(None)]
        );
        fs::write(
            &file.0,
            format!("{HEADER}57.000 Script [Info]: ProjectionManager.lua: LoadingCompleteEnd\n"),
        )
        .unwrap();
        assert_eq!(tail.poll(at(57)).unwrap(), [RewardSignal::PickerClosed]);
        assert!(tail.poll(at(58)).unwrap().is_empty());
    }

    #[test]
    fn picker_uses_fresh_mission_era_and_clears_it_after_the_mission() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append("50.000     activeMissionTag=VoidT1\n51.000 Script [Info]: ProjectionManager.lua: LoadingCompleteEnd\n");
        assert_eq!(
            tail.poll(at(52)).unwrap(),
            [RewardSignal::PickerOpened(Some("Lith"))]
        );
        file.append("53.000 Sys [Info]: InitMapping for all devices with bindings\n54.000 Sys [Info]: EOM missionLocationUnlocked=example\n55.000 Script [Info]: ProjectionManager.lua: LoadingCompleteEnd\n");
        assert_eq!(
            tail.poll(at(56)).unwrap(),
            [RewardSignal::PickerClosed, RewardSignal::PickerOpened(None)]
        );
        assert_eq!(
            mission_tag(r#"    {"activeMissionTag":"VoidT2"}"#),
            Some("VoidT2")
        );
        assert_eq!(mission_tag("otheractiveMissionTag=VoidT2"), None);
    }

    #[test]
    fn picker_reopens_after_a_confirmed_exit_even_inside_the_reward_suppression_window() {
        let file = Fixture::new();
        let mut tail = file.tail();
        file.append("50.000 Script [Info]: ProjectionManager.lua: LoadingCompleteEnd\n");
        assert_eq!(
            tail.poll(at(51)).unwrap(),
            [RewardSignal::PickerOpened(None)]
        );

        file.append("51.200 Sys [Info]: InitMapping for all devices with bindings\n51.200 Script [Info]: ProjectionManager.lua: PopulateInventoryGrid\n51.600 Script [Info]: ProjectionManager.lua: LoadingCompleteEnd\n");
        assert_eq!(
            tail.poll(at(52)).unwrap(),
            [RewardSignal::PickerClosed, RewardSignal::PickerOpened(None)]
        );
    }
}
