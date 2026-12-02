//! Following the router's log. Read-only: a missing log stays missing.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

/// Lines kept in memory.
const KEEP: usize = 2000;
/// How much of an existing log to read at the start, and at most per poll.
const CHUNK: u64 = 256 * 1024;

/// The tail of the log and where reading stopped.
#[derive(Debug)]
pub struct LogTail {
    path: PathBuf,
    /// Identifies the file read so far, to notice rotation.
    id: Option<FileId>,
    offset: u64,
    /// A line still being written.
    partial: String,
    lines: VecDeque<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct FileId {
    dev: u64,
    ino: u64,
}

#[cfg(unix)]
fn file_id(m: &fs::Metadata) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt;
    Some(FileId {
        dev: m.dev(),
        ino: m.ino(),
    })
}

#[cfg(not(unix))]
fn file_id(_: &fs::Metadata) -> Option<FileId> {
    None
}

impl LogTail {
    pub fn new(path: PathBuf) -> Self {
        LogTail {
            path,
            id: None,
            offset: 0,
            partial: String::new(),
            lines: VecDeque::new(),
        }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn lines(&self) -> &VecDeque<String> {
        &self.lines
    }

    /// Reads what was appended since the last call and returns how many
    /// lines it added. The router rotates the log by renaming it, so a new
    /// file, or one shorter than what was read, starts over from its top.
    pub fn poll(&mut self) -> usize {
        let Ok(meta) = fs::metadata(&self.path) else {
            return 0;
        };
        let id = file_id(&meta);
        let first = self.id.is_none() && self.offset == 0;
        if (self.id.is_some() && id != self.id) || meta.len() < self.offset {
            self.offset = 0;
            self.partial.clear();
        }
        self.id = id;
        if first {
            // Start near the end of an existing log, at a line boundary.
            self.offset = meta.len().saturating_sub(CHUNK);
        }
        let Ok(mut f) = File::open(&self.path) else {
            return 0;
        };
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return 0;
        }
        let mut buf = Vec::new();
        let Ok(n) = f.take(CHUNK).read_to_end(&mut buf) else {
            return 0;
        };
        self.offset = self.offset.saturating_add(n as u64);
        let mut text = String::from_utf8_lossy(&buf).into_owned();
        if first && self.offset > n as u64 {
            // Drop the line the start offset cut into.
            text = text
                .split_once('\n')
                .map(|(_, r)| r.to_string())
                .unwrap_or_default();
        }
        self.partial.push_str(&text);
        let mut added = 0usize;
        while let Some((line, rest)) = self.partial.split_once('\n') {
            self.lines.push_back(line.to_string());
            self.partial = rest.to_string();
            added = added.saturating_add(1);
        }
        while self.lines.len() > KEEP {
            self.lines.pop_front();
        }
        added
    }
}

/// A log line split into its timestamp and message.
pub fn split(line: &str) -> (&str, &str) {
    match line.split_once(' ') {
        Some((ts, rest)) if ts.len() == 20 && ts.ends_with('Z') => (ts, rest),
        _ => ("", line),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn append(p: &std::path::Path, s: &str) {
        fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(p)
            .unwrap()
            .write_all(s.as_bytes())
            .unwrap();
    }

    #[test]
    fn follows_appends_and_partial_lines() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("atc.log");
        let mut t = LogTail::new(p.clone());
        assert_eq!(t.poll(), 0, "a missing log is no error");
        assert!(!p.exists(), "the tail never creates the log");

        append(&p, "one\ntw");
        assert_eq!(t.poll(), 1);
        assert_eq!(t.lines(), &["one"]);
        append(&p, "o\n");
        assert_eq!(t.poll(), 1);
        assert_eq!(t.lines(), &["one", "two"]);
        assert_eq!(t.poll(), 0, "nothing new");
    }

    #[test]
    fn starts_over_after_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("atc.log");
        append(&p, "old 1\nold 2\n");
        let mut t = LogTail::new(p.clone());
        t.poll();
        fs::rename(&p, p.with_extension("log.old")).unwrap();
        append(&p, "new 1\n");
        assert_eq!(t.poll(), 1);
        assert_eq!(t.lines(), &["old 1", "old 2", "new 1"]);
    }

    #[test]
    fn starts_near_the_end_of_a_long_log() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("atc.log");
        let line = "x".repeat(99) + "\n";
        append(&p, &line.repeat(5000));
        let mut t = LogTail::new(p);
        t.poll();
        assert!(t.lines().len() <= KEEP);
        assert!(
            t.lines().iter().all(|l| l.len() == 99),
            "a cut line was kept"
        );
    }

    #[test]
    fn splits_the_timestamp() {
        assert_eq!(
            split("2026-11-26T22:05:26Z https://example.com -> brave/Work (jira)"),
            (
                "2026-11-26T22:05:26Z",
                "https://example.com -> brave/Work (jira)"
            )
        );
        assert_eq!(split("no timestamp"), ("", "no timestamp"));
    }
}
