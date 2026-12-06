//! Read-only, forward-only signal source for Warframe's reward choice screen.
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RewardSignal {
    Candidate,
    Ready,
    Closed,
}

pub(crate) struct RewardTail {
    path: PathBuf,
    cursor: Option<u64>,
    checkpoint: Vec<u8>,
    partial: Vec<u8>,
    skip_partial: bool,
    utc_offset_ms: Option<i64>,
    active_since_ms: Option<i64>,
    ready: bool,
}

impl RewardTail {
    pub(crate) fn open(path: PathBuf) -> io::Result<Self> {
        let mut tail = Self {
            path,
            cursor: None,
            checkpoint: Vec::new(),
            partial: Vec::new(),
            skip_partial: false,
            utc_offset_ms: None,
            active_since_ms: None,
            ready: false,
        };
        let file = File::open(&tail.path)?;
        tail.seek_to_end(file)?;
        Ok(tail)
    }

    fn seek_to_end(&mut self, mut file: File) -> io::Result<()> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Journal invalide.",
            ));
        }
        let end = metadata.len();
        let mut header = Vec::new();
        (&mut file)
            .take(end.min(HEADER_BYTES))
            .read_to_end(&mut header)?;
        self.utc_offset_ms = header
            .split_inclusive(|&byte| byte == b'\n')
            .filter_map(|line| line.strip_suffix(b"\n").and_then(stamped_line))
            .find_map(|(uptime, event)| utc_offset(event, uptime));
        self.checkpoint = read_checkpoint(&mut file, end)?;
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
                self.close(&mut signals);
                return Ok(signals);
            }
            Err(error) => return Err(error),
        };
        let Some(cursor) = self.cursor else {
            self.seek_to_end(file)?;
            return Ok(signals);
        };
        let len = file.metadata()?.len();
        if len < cursor
            || len - cursor > MAX_APPEND_BYTES
            || read_checkpoint(&mut file, cursor)? != self.checkpoint
        {
            self.close(&mut signals);
            self.seek_to_end(file)?;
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
        Ok(signals)
    }

    fn close(&mut self, signals: &mut Vec<RewardSignal>) {
        if self.active_since_ms.take().is_some() {
            // Opening then closing within one flush describes an expired screen.
            signals.retain(|signal| *signal == RewardSignal::Closed);
            if signals.is_empty() {
                signals.push(RewardSignal::Closed);
            }
        }
        self.ready = false;
    }

    fn observe(&mut self, uptime: i64, event: &str, now: i64, signals: &mut Vec<RewardSignal>) {
        if event.starts_with(UTC_MARKER) {
            self.close(signals);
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
        match parse_marker(event) {
            Some(RewardSignal::Candidate) if self.active_since_ms.is_none() => {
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

fn parse_marker(event: &str) -> Option<RewardSignal> {
    let (target, message) = event.split_once(" [Info]: ")?;
    if !matches!(target, "Sys" | "Script" | "Game") {
        return None;
    }
    let message = message.trim().to_ascii_lowercase();
    if ["pause countdown done", "got rewards"]
        .iter()
        .any(|marker| {
            message
                .strip_prefix(marker)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with(['.', '!', ',', ':', '(']))
        })
    {
        return Some(RewardSignal::Candidate);
    }
    let (_, script_message) = message
        .strip_prefix("projectionrewardchoice.lua")?
        .split_once(':')?;
    let script_message = script_message.trim_start();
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
}
