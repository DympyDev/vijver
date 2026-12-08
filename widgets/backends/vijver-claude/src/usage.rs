//! Tokens used today, counted from Claude Code's transcripts on this PC: every reply
//! Claude wrote today (local time) in a session's transcript or one of its sub-agents'
//! (`<project>/<session>/subagents/agent-*.jsonl`). Nothing leaves the PC; this is what
//! the transcripts say, not the plan's limits (those live with Anthropic).
//!
//! A file is read once, then only what was added to it. Claude Code writes a reply in
//! several records (one per content block), each with the same usage: a reply counts
//! once, by its message id. At midnight the count starts over.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};

/// Tokens: what Claude wrote (`output`), and everything a reply took (`total`: input,
/// cache writes and reads, and output).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Tokens {
    pub output: u64,
    pub total: u64,
}

impl Tokens {
    fn add(&mut self, other: Tokens) {
        self.output += other.output;
        self.total += other.total;
    }

    pub fn json(self) -> Value {
        serde_json::json!({ "output": self.output, "total": self.total })
    }
}

/// One transcript, read up to `offset` (the end of its last whole line).
#[derive(Default)]
struct File {
    offset: u64,
    tokens: Tokens,
    seen: HashSet<String>,
}

#[derive(Default)]
pub struct Usage {
    /// The day the counts are for (local midnight, in UTC milliseconds).
    day: i64,
    files: HashMap<PathBuf, File>,
}

/// Days since 1970-01-01 of a calendar date (Howard Hinnant's days_from_civil).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn system_ms(t: &SYSTEMTIME) -> i64 {
    let day = days(t.wYear as i64, t.wMonth as i64, t.wDay as i64);
    ((day * 24 + t.wHour as i64) * 60 + t.wMinute as i64) * 60_000 + t.wSecond as i64 * 1000 + t.wMilliseconds as i64
}

/// Today's local midnight, in UTC milliseconds.
fn local_midnight() -> i64 {
    // SAFETY: plain queries of the clock.
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let (local, utc) = (system_ms(&local), system_ms(&utc));
    let offset = local - utc;
    local - local.rem_euclid(86_400_000) - offset
}

/// An ISO 8601 UTC timestamp (`2026-12-08T15:53:18.123Z`) in milliseconds.
fn timestamp_ms(s: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let ms = s.get(20..23).and_then(|f| f.parse::<i64>().ok()).unwrap_or(0);
    Some(((days(n(0..4)?, n(5..7)?, n(8..10)?) * 24 + n(11..13)?) * 60 + n(14..16)?) * 60_000 + n(17..19)? * 1000 + ms)
}

/// The session a transcript belongs to: its own name, or the folder a sub-agent's is in.
fn session_of(path: &Path) -> Option<String> {
    let parent = path.parent()?;
    if parent.file_name()? == "subagents" {
        return Some(parent.parent()?.file_name()?.to_string_lossy().into_owned());
    }
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

impl Usage {
    pub fn new() -> Self {
        Usage::default()
    }

    /// Today's tokens on this PC, and each session's (its sub-agents' included).
    pub fn scan(&mut self, root: &Path) -> (Tokens, HashMap<String, Tokens>) {
        let midnight = local_midnight();
        if midnight != self.day {
            self.day = midnight;
            self.files.clear();
        }
        let since = SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(midnight.max(0) as u64);
        let mut seen_files = HashSet::new();
        let (mut all, mut by_session) = (Tokens::default(), HashMap::<String, Tokens>::new());
        for path in transcripts(root, since) {
            let file = self.files.entry(path.clone()).or_default();
            read_new(&path, file, midnight);
            if let Some(session) = session_of(&path) {
                by_session.entry(session).or_default().add(file.tokens);
            }
            all.add(file.tokens);
            seen_files.insert(path);
        }
        self.files.retain(|p, _| seen_files.contains(p));
        (all, by_session)
    }
}

/// Every transcript written to since `since`: sessions' and their sub-agents'.
fn transcripts(root: &Path, since: SystemTime) -> Vec<PathBuf> {
    let recent = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| t >= since);
    let mut out = Vec::new();
    for project in std::fs::read_dir(root).into_iter().flatten().flatten() {
        if !project.path().is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(project.path()).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|x| x == "jsonl") && recent(&path) {
                out.push(path);
            } else if path.is_dir() {
                let agents = path.join("subagents");
                for agent in std::fs::read_dir(&agents).into_iter().flatten().flatten() {
                    let a = agent.path();
                    if a.extension().is_some_and(|x| x == "jsonl") && recent(&a) {
                        out.push(a);
                    }
                }
            }
        }
    }
    out
}

/// Read what was added to `path` since `file.offset`, counting today's replies.
fn read_new(path: &Path, file: &mut File, midnight: i64) {
    let Ok(mut f) = std::fs::File::open(path) else { return };
    let Ok(len) = f.metadata().map(|m| m.len()) else { return };
    if len < file.offset {
        // Rewritten: count it again.
        *file = File::default();
    }
    if len == file.offset || f.seek(SeekFrom::Start(file.offset)).is_err() {
        return;
    }
    let mut buf = Vec::with_capacity((len - file.offset) as usize);
    if f.read_to_end(&mut buf).is_err() {
        return;
    }
    // Only whole lines: one still being written is read next time.
    let Some(end) = buf.iter().rposition(|&b| b == b'\n') else { return };
    file.offset += end as u64 + 1;
    for line in buf[..end].split(|&b| b == b'\n') {
        // Most records aren't replies with usage: skip them without parsing.
        if !contains(line, b"\"usage\"") || !contains(line, b"\"assistant\"") {
            continue;
        }
        let Ok(j) = serde_json::from_slice::<Value>(line) else { continue };
        if j["type"].as_str() != Some("assistant") {
            continue;
        }
        let u = &j["message"]["usage"];
        if !u.is_object() || j["timestamp"].as_str().and_then(timestamp_ms).is_none_or(|t| t < midnight) {
            continue;
        }
        let id = j["message"]["id"].as_str().or(j["requestId"].as_str()).unwrap_or("").to_string();
        if !id.is_empty() && !file.seen.insert(id) {
            continue;
        }
        let n = |k: &str| u[k].as_u64().unwrap_or(0);
        let output = n("output_tokens");
        file.tokens.add(Tokens { output, total: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens") + output });
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_timestamps() {
        assert_eq!(timestamp_ms("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(timestamp_ms("1970-01-02T00:00:01.500Z"), Some(86_400_000 + 1500));
        assert_eq!(timestamp_ms("2026-12-08T15:53:18Z"), Some(days(2026, 12, 8) * 86_400_000 + ((15 * 60 + 53) * 60 + 18) * 1000));
        assert_eq!(timestamp_ms("nonsense"), None);
    }

    #[test]
    fn counts_a_reply_once_and_only_today() {
        let dir = std::env::temp_dir().join(format!("vijver-claude-usage-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("s.jsonl");
        let reply = |id: &str, ts: &str, out: u64| {
            format!(
                r#"{{"type":"assistant","timestamp":"{ts}","message":{{"id":"{id}","usage":{{"input_tokens":10,"cache_creation_input_tokens":5,"cache_read_input_tokens":100,"output_tokens":{out}}}}}}}"#
            )
        };
        let midnight = days(2026, 12, 8) * 86_400_000;
        let text = [
            reply("a", "2026-12-08T09:00:00.000Z", 7),
            // The same reply's second content block: counted once.
            reply("a", "2026-12-08T09:00:01.000Z", 7),
            reply("b", "2026-12-08T10:00:00.000Z", 3),
            // Yesterday's: not counted.
            reply("c", "2026-12-07T23:00:00.000Z", 50),
            r#"{"type":"user","message":{"content":"hi"}}"#.to_string(),
        ]
        .join("\n")
            + "\n";
        std::fs::write(&path, &text).unwrap();
        let mut file = File::default();
        read_new(&path, &mut file, midnight);
        // "a" once (7 out, 10 + 5 + 100 + 7 in all) and "b" (3 out, 118 in all).
        assert_eq!(file.tokens, Tokens { output: 10, total: 122 + 118 });
        // A line still being written isn't read until it's whole.
        std::fs::write(&path, text.clone() + &reply("d", "2026-12-08T11:00:00.000Z", 1)).unwrap();
        read_new(&path, &mut file, midnight);
        assert_eq!(file.tokens.output, 10);
        std::fs::write(&path, text + &reply("d", "2026-12-08T11:00:00.000Z", 1) + "\n").unwrap();
        read_new(&path, &mut file, midnight);
        assert_eq!(file.tokens.output, 11);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
