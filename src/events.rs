//! Append-only, durable JSONL audit log.
//!
//! Every phase of every round is one JSON object per line. Writes are flushed
//! and `sync_data`-ed so a power cut cannot silently drop evidence.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ports::EvidenceSink;

/// A scalar carried in an event payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Num(u128),
    List(Vec<String>),
}

impl Value {
    pub fn to_json(&self) -> String {
        match self {
            Value::Str(s) => format!("\"{}\"", escape(s)),
            Value::Num(n) => n.to_string(),
            Value::List(items) => {
                let body: Vec<String> = items.iter().map(|s| format!("\"{}\"", escape(s))).collect();
                format!("[{}]", body.join(","))
            }
        }
    }
}

/// JSON string escaping (no dependency needed).
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(ch) = it.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('u') => {
                let hex: String = (0..4).filter_map(|_| it.next()).collect();
                if let Ok(code) = u32::from_str_radix(&hex, 16) {
                    if let Some(c) = char::from_u32(code) {
                        out.push(c);
                    }
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// Locate a field's value slice without allocating a search needle.
/// Called once per field per log line, so keeping it allocation-free matters.
fn value_slice<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let bytes = line.as_bytes();
    let needle = key.as_bytes();
    let mut i = 0usize;
    while i + needle.len() + 3 <= bytes.len() {
        if bytes[i] == b'"'
            && &bytes[i + 1..i + 1 + needle.len()] == needle
            && bytes[i + 1 + needle.len()] == b'"'
            && bytes[i + 2 + needle.len()] == b':'
        {
            let mut start = i + needle.len() + 3;
            while start < bytes.len() && bytes[start] == b' ' {
                start += 1;
            }
            return Some(&line[start..]);
        }
        i += 1;
    }
    None
}

/// Read a numeric field from a JSON line written by this module.
pub fn extract_num(line: &str, key: &str) -> Option<u128> {
    let rest = value_slice(line, key)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Read a string field from a JSON line written by this module.
pub fn extract_str(line: &str, key: &str) -> Option<String> {
    let rest = value_slice(line, key)?;
    let rest = rest.strip_prefix('"')?;
    let mut escaped = false;
    let mut end = None;
    for (index, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => {
                end = Some(index);
                break;
            }
            _ => {}
        }
    }
    Some(unescape(&rest[..end?]))
}

/// Read a JSON array of strings from a field written by this module.
pub fn extract_list(line: &str, key: &str) -> Vec<String> {
    let Some(rest) = value_slice(line, key).and_then(|s| s.strip_prefix('[')) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_string {
            current.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            if in_string {
                items.push(unescape(&current));
                current.clear();
                in_string = false;
            } else {
                in_string = true;
            }
            continue;
        }
        if ch == ']' && !in_string {
            break;
        }
        if in_string {
            current.push(ch);
        }
    }
    items
}

/// One audit record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub seq: u64,
    pub ts_ms: u128,
    pub round: u64,
    pub kind: String,
    pub model: String,
    pub payload: Vec<(String, Value)>,
}

impl Event {
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        out.push_str(&format!("\"seq\":{},", self.seq));
        out.push_str(&format!("\"ts_ms\":{},", self.ts_ms));
        out.push_str(&format!("\"round\":{},", self.round));
        out.push_str(&format!("\"kind\":\"{}\",", escape(&self.kind)));
        out.push_str(&format!("\"model\":\"{}\",", escape(&self.model)));
        out.push_str("\"payload\":{");
        let fields: Vec<String> = self
            .payload
            .iter()
            .map(|(key, value)| format!("\"{}\":{}", escape(key), value.to_json()))
            .collect();
        out.push_str(&fields.join(","));
        out.push_str("}}");
        out
    }
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

/// Last sequence recorded in the log, read from a bounded tail.
fn last_seq(path: &Path) -> io::Result<u64> {
    if !path.exists() {
        return Ok(0);
    }
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    if length == 0 {
        return Ok(0);
    }
    file.seek(SeekFrom::Start(length.saturating_sub(8192)))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    Ok(String::from_utf8_lossy(&tail)
        .lines()
        .last()
        .and_then(|line| extract_num(line, "seq"))
        .unwrap_or(0) as u64)
}

/// Handle to the event log, keeping a live append cursor and sequence.
pub struct EventLog {
    pub path: PathBuf,
    seq: u64,
    file: File,
}

impl EventLog {
    /// Open (or create) a log, resuming the sequence from the last record.
    /// Reads at most a fixed tail, so reopening a large log stays O(1).
    pub fn open(path: &Path) -> io::Result<Self> {
        let max_seq = last_seq(path)?;
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            seq: max_seq,
            file,
        })
    }

    /// Append one record and make it durable before returning. The sequence is
    /// re-read from disk first: autopilot keeps an outer handle while a nested
    /// session opens its own handle, and a stale counter would duplicate seqs.
    pub fn append(
        &mut self,
        round: u64,
        kind: &str,
        model: &str,
        payload: Vec<(String, Value)>,
    ) -> io::Result<u64> {
        self.seq = last_seq(&self.path)?.max(self.seq) + 1;
        let event = Event {
            seq: self.seq,
            ts_ms: now_ms(),
            round,
            kind: kind.to_string(),
            model: model.to_string(),
            payload,
        };
        let mut line = event.to_json();
        line.push('\n');
        self.file.write_all(line.as_bytes())?;
        self.file.flush()?;
        self.file.sync_data()?;
        Ok(self.seq)
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Read all raw JSONL lines (the report surface).
    pub fn read_lines(path: &Path) -> io::Result<Vec<String>> {
        if !path.exists() {
            return Ok(Vec::new());
        }
        BufReader::new(File::open(path)?).lines().collect()
    }
}

impl EvidenceSink for EventLog {
    fn record(
        &mut self,
        round: u64,
        kind: &str,
        model: &str,
        payload: Vec<(String, Value)>,
    ) -> io::Result<u64> {
        self.append(round, kind, model, payload)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn extract_list_preserves_closing_bracket_inside_quoted_item() {
        let line = "{\"kind\":\"functions_added\",\"payload\":{\"signature\":[\"fn(xs: &[i64]) -> Vec<i64>\"]}}";
        assert_eq!(
            extract_list(line, "signature"),
            vec!["fn(xs: &[i64]) -> Vec<i64>".to_string()]
        );
    }

    use super::*;

    #[test]
    fn escape_roundtrip_for_special_characters() {
        let original = "a\"b\\c\nd\te";
        assert_eq!(unescape(&escape(original)), original);
    }

    #[test]
    fn extract_fields_from_own_json() {
        let event = Event {
            seq: 7,
            ts_ms: 123,
            round: 2,
            kind: "probe".into(),
            model: "local-\"q\"".into(),
            payload: vec![
                ("count".into(), Value::Num(3)),
                ("names".into(), Value::List(vec!["a".into(), "b".into()])),
            ],
        };
        let line = event.to_json();
        assert_eq!(extract_num(&line, "seq"), Some(7));
        assert_eq!(extract_str(&line, "model"), Some("local-\"q\"".into()));
    }

    #[test]
    fn two_open_handles_cannot_duplicate_a_sequence() {
        let dir = std::env::temp_dir().join(format!("harness-log-two-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("events.jsonl");
        let _ = std::fs::remove_file(&path);
        let mut outer = EventLog::open(&path).unwrap();
        let mut inner = EventLog::open(&path).unwrap();
        outer.append(1, "autopilot_cycle", "autopilot", vec![]).unwrap();
        let seq = inner.append(1, "task_step", "model", vec![]).unwrap();
        assert_eq!(seq, 2, "a second handle must not reuse sequence 1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_appends_and_resumes_sequence() {
        let dir = std::env::temp_dir().join(format!("harness-log-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("events.jsonl");
        let _ = std::fs::remove_file(&path);
        {
            let mut log = EventLog::open(&path).unwrap();
            log.append(1, "round_start", "m", vec![]).unwrap();
            assert_eq!(log.seq(), 1);
        }
        {
            let mut log = EventLog::open(&path).unwrap();
            assert_eq!(log.seq(), 1);
            log.append(1, "round_end", "m", vec![]).unwrap();
            assert_eq!(log.seq(), 2);
        }
        let lines = EventLog::read_lines(&path).unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains("\"kind\":\"round_end\""));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
