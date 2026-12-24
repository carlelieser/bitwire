//! The log file sink (ARCHITECTURE §12.2): each line written whole, with
//! its time and level, to `<process>.log` in the logs folder, rotated to
//! `.1` … `.4` past a size. A line that cannot be written is counted and
//! dropped, never retried: logging never stops the process.

mod disk;
mod utc;

use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bw_core::log_line::{LogLine, Logged};
use bw_core::ports::ClockPort;

pub use disk::{LogDisk, LogsFolder};

/// The size past which the file rotates: 10 MB.
pub const ROTATE_AT: u64 = 10_000_000;

/// The older files kept beside the current one, `.1` the newest.
pub const OLDER_KEPT: u32 = 4;

/// One process's log file.
pub struct LogFile {
    disk: Box<dyn LogDisk>,
    name: String,
    clock: Arc<dyn ClockPort>,
    rotate_at: u64,
    /// Held while a line is checked against the size, rotated, and written,
    /// so this process's lines never cross.
    writing: Mutex<()>,
    failures: AtomicU64,
}

impl LogFile {
    /// `<process>.log` on `disk`, its lines dated by `clock`.
    pub fn new(disk: Box<dyn LogDisk>, process: &str, clock: Arc<dyn ClockPort>) -> Self {
        Self {
            disk,
            name: format!("{process}.log"),
            clock,
            rotate_at: ROTATE_AT,
            writing: Mutex::new(()),
            failures: AtomicU64::new(0),
        }
    }

    /// The same file, rotated past `bytes` instead of [`ROTATE_AT`].
    #[must_use]
    pub fn rotating_at(self, bytes: u64) -> Self {
        Self {
            rotate_at: bytes,
            ..self
        }
    }

    /// Writes `line` whole, in one write; counts it among the failures
    /// when the disk refuses it.
    pub fn write(&self, line: &dyn LogLine) {
        let text = self.text(line);
        let _writing = self
            .writing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.append(text.as_bytes()).is_err() {
            self.failures.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The lines the disk refused since the file was opened.
    pub fn failures(&self) -> u64 {
        self.failures.load(Ordering::Relaxed)
    }

    /// `<time> <level>: <text>`, a line break in the text written as `\n`
    /// so the line stays one.
    fn text(&self, line: &dyn LogLine) -> String {
        let logged = Logged(line).to_string();
        let mut text = utc::written(self.clock.wall());
        let _ = write!(text, " {}: ", line.level().name());
        for character in logged.chars() {
            match character {
                '\n' => text.push_str("\\n"),
                '\r' => text.push_str("\\r"),
                other => text.push(other),
            }
        }
        text.push('\n');
        text
    }

    fn append(&self, bytes: &[u8]) -> std::io::Result<()> {
        let size = self.disk.size(&self.name)?;
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let is_full = size > 0 && size.saturating_add(len) > self.rotate_at;
        if is_full {
            self.rotate()?;
        }
        self.disk.append(&self.name, bytes)
    }

    /// `.3` to `.4`, replacing it, and so on down to the current file to `.1`.
    fn rotate(&self) -> std::io::Result<()> {
        for older in (1..OLDER_KEPT).rev() {
            self.disk.rename(&self.older(older), &self.older(older + 1))?;
        }
        self.disk.rename(&self.name, &self.older(1))
    }

    fn older(&self, number: u32) -> String {
        format!("{}.{number}", self.name)
    }
}
