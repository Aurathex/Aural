//! Local diagnostic log: what happened to each dictation, so a pill that "opened and
//! vanished" can be explained. One line per event, kept in the data folder's `logs\`
//! and rotated (`aural.log`, `aural.1.log`, `aural.2.log`, about 1 MB each).
//!
//! Privacy: never audio, never transcript or clipboard text. Callers pass only event
//! names, key codes, durations, levels and error kinds. Nothing leaves the PC.

use std::fmt::Display;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_BYTES: u64 = 1 << 20;
pub const FILES: usize = 3;
pub const FILE_NAME: &str = "aural.log";

pub struct DiagLog {
    dir: PathBuf,
    max_bytes: u64,
    files: usize,
    state: Mutex<Option<(File, u64)>>,
}

impl DiagLog {
    pub fn new(dir: impl Into<PathBuf>, max_bytes: u64, files: usize) -> Self {
        Self {
            dir: dir.into(),
            max_bytes,
            files: files.max(1),
            state: Mutex::new(None),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, n: usize) -> PathBuf {
        if n == 0 {
            self.dir.join(FILE_NAME)
        } else {
            self.dir.join(format!("aural.{n}.log"))
        }
    }

    fn rotate(&self) {
        let _ = std::fs::remove_file(self.path(self.files - 1));
        for n in (0..self.files - 1).rev() {
            let _ = std::fs::rename(self.path(n), self.path(n + 1));
        }
    }

    fn open(&self) -> Option<(File, u64)> {
        std::fs::create_dir_all(&self.dir).ok()?;
        let f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path(0))
            .ok()?;
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        Some((f, len))
    }

    /// Append one line. Never fails the caller: a log that cannot be written is skipped.
    pub fn write(&self, event: &str, fields: &[(&str, &dyn Display)]) {
        let line = format_line(now_ms(), event, fields);
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if state.is_none() {
            *state = self.open();
        }
        let needs_rotation = matches!(&*state, Some((_, len)) if *len > 0 && len + line.len() as u64 > self.max_bytes);
        if needs_rotation {
            *state = None; // close before renaming
            self.rotate();
            *state = self.open();
        }
        if let Some((f, len)) = state.as_mut() {
            if f.write_all(line.as_bytes()).is_ok() {
                *len += line.len() as u64;
            }
        }
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `2026-12-15T21:04:05.123Z hotkey_down key=0x5b held_ms=12`
pub fn format_line(unix_ms: u64, event: &str, fields: &[(&str, &dyn Display)]) -> String {
    let mut line = format!("{} {}", utc(unix_ms), clean(event));
    for (k, v) in fields {
        line.push(' ');
        line.push_str(&clean(k));
        line.push('=');
        line.push_str(&clean(&v.to_string()));
    }
    line.push_str("\r\n");
    line
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// ISO 8601 UTC with milliseconds, from Unix milliseconds.
pub fn utc(unix_ms: u64) -> String {
    let secs = unix_ms / 1000;
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!(
        "{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}.{:03}Z",
        unix_ms % 1000
    )
}

static GLOBAL: OnceLock<DiagLog> = OnceLock::new();

/// Start the app-wide log in `dir` (the data folder's `logs`). Later calls are ignored.
pub fn init(dir: impl Into<PathBuf>) {
    let _ = GLOBAL.set(DiagLog::new(dir, MAX_BYTES, FILES));
}

/// The folder the app-wide log writes to, once started.
pub fn dir() -> Option<&'static Path> {
    GLOBAL.get().map(DiagLog::dir)
}

/// Record one event in the app-wide log (nothing happens before `init`).
pub fn event(name: &str, fields: &[(&str, &dyn Display)]) {
    if let Some(log) = GLOBAL.get() {
        log.write(name, fields);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_have_a_utc_time_the_event_and_its_fields() {
        let line = format_line(
            1_765_832_645_123,
            "hotkey_down",
            &[("key", &"0x5b"), ("n", &3)],
        );
        assert_eq!(
            line,
            "2025-12-15T21:04:05.123Z hotkey_down key=0x5b n=3\r\n"
        );
    }

    #[test]
    fn utc_handles_leap_days_and_the_epoch() {
        assert_eq!(utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(utc(951_782_400_000), "2000-02-29T00:00:00.000Z");
    }

    #[test]
    fn fields_cannot_start_a_new_line() {
        let line = format_line(0, "x", &[("why", &"a\r\nb")]);
        assert_eq!(line.matches("\r\n").count(), 1);
    }

    #[test]
    fn rotates_and_keeps_three_files() {
        let tmp = tempfile::tempdir().unwrap();
        let log = DiagLog::new(tmp.path().join("logs"), 200, 3);
        for i in 0..40 {
            log.write("event", &[("i", &i)]);
        }
        let mut names: Vec<_> = std::fs::read_dir(tmp.path().join("logs"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["aural.1.log", "aural.2.log", "aural.log"]);
        for n in &names {
            let len = std::fs::metadata(tmp.path().join("logs").join(n))
                .unwrap()
                .len();
            assert!(len <= 200, "{n}: {len}");
        }
        let newest = std::fs::read_to_string(tmp.path().join("logs/aural.log")).unwrap();
        assert!(newest.contains("i=39"));
    }

    #[test]
    fn an_unwritable_folder_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("not-a-dir");
        std::fs::write(&file, "x").unwrap();
        let log = DiagLog::new(file.join("logs"), 200, 3);
        log.write("event", &[]); // must not panic
    }
}
