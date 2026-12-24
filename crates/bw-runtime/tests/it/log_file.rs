//! The log file sink (ARCHITECTURE §12.2): whole lines with their time and
//! level, rotated past a size into four older files, and a refused write
//! counted, never retried.

use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Mutex};

use bw_core::log_line::{Level, Said};
use bw_core::time::Timestamp;
use bw_runtime::log_file::{LogDisk, LogFile, LogsFolder};
use bw_testkit::fakes::FakeClock;

/// 2026-12-24T09:50:45Z.
const AT: Timestamp = Timestamp(1_798_105_845);
const TIME: &str = "2026-12-24T09:50:45Z";

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::new(AT))
}

fn warning(text: &str) -> Said<'_> {
    Said {
        level: Level::Warning,
        text,
    }
}

fn in_folder(folder: &Path, rotate_at: u64) -> LogFile {
    let disk = LogsFolder::new(folder.join("logs"));
    LogFile::new(Box::new(disk), "engine", clock()).rotating_at(rotate_at)
}

fn read(folder: &Path, file: &str) -> String {
    std::fs::read_to_string(folder.join("logs").join(file)).unwrap_or_default()
}

/// A disk that records each write, and refuses them while it is full.
#[derive(Default)]
struct Recording {
    is_full: AtomicBool,
    writes: Mutex<Vec<String>>,
}

impl Recording {
    fn writes(&self) -> Vec<String> {
        self.writes.lock().expect("writes").clone()
    }
}

impl LogDisk for Recording {
    fn size(&self, _: &str) -> io::Result<u64> {
        Ok(0)
    }

    fn append(&self, _: &str, bytes: &[u8]) -> io::Result<()> {
        if self.is_full.load(Ordering::SeqCst) {
            return Err(io::Error::from(ErrorKind::StorageFull));
        }
        let text = String::from_utf8(bytes.to_vec()).expect("text");
        self.writes.lock().expect("writes").push(text);
        Ok(())
    }

    fn rename(&self, _: &str, _: &str) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_line_holds_the_clocks_time_its_level_and_its_text_on_one_line() {
    let disk = Arc::new(Recording::default());
    let log = LogFile::new(Box::new(Arc::clone(&disk)), "engine", clock());

    log.write(&warning("one\nline"));

    assert_eq!(disk.writes(), [format!("{TIME} warning: one\\nline\n")]);
}

#[test]
fn each_line_reaches_the_disk_in_one_write() {
    let disk = Arc::new(Recording::default());
    let log = LogFile::new(Box::new(Arc::clone(&disk)), "engine", clock());

    for text in ["first", "second", "third"] {
        log.write(&warning(text));
    }

    let writes = disk.writes();
    assert_eq!(writes.len(), 3, "{writes:?}");
    for (write, text) in writes.iter().zip(["first", "second", "third"]) {
        assert_eq!(write, &format!("{TIME} warning: {text}\n"));
    }
}

#[test]
fn a_full_disk_counts_the_line_it_refused_and_the_next_line_is_written() {
    let disk = Arc::new(Recording::default());
    let log = LogFile::new(Box::new(Arc::clone(&disk)), "engine", clock());
    disk.is_full.store(true, Ordering::SeqCst);

    log.write(&warning("refused"));
    disk.is_full.store(false, Ordering::SeqCst);
    log.write(&warning("after"));

    assert_eq!(log.failures(), 1);
    assert_eq!(disk.writes(), [format!("{TIME} warning: after\n")]);
}

/// Each line is `TIME warning: line NN\n`, 38 bytes: five fit in 200.
#[test]
fn lines_past_the_limit_rotate_into_four_older_files_at_most() {
    let dir = tempfile::tempdir().expect("temp dir");
    let log = in_folder(dir.path(), 200);

    for number in 0..60 {
        log.write(&warning(&format!("line {number:02}")));
    }

    let mut names: Vec<String> = std::fs::read_dir(dir.path().join("logs"))
        .into_iter()
        .flatten()
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let files = [
        "engine.log",
        "engine.log.1",
        "engine.log.2",
        "engine.log.3",
        "engine.log.4",
    ];
    assert_eq!(names, files);
    let mut lines = Vec::new();
    for file in files.iter().rev() {
        let text = read(dir.path(), file);
        assert!(text.len() <= 200, "{file} holds {} bytes", text.len());
        assert!(text.ends_with('\n'), "{file} ends inside a line: {text:?}");
        lines.extend(text.lines().map(str::to_owned));
    }
    let kept: Vec<String> = (35..60)
        .map(|number| format!("{TIME} warning: line {number}"))
        .collect();
    assert_eq!(lines, kept);
}

/// Two files open on the same folder, as two processes have them. Whatever
/// order the system gives their writes, each is one whole line in append
/// mode, so every line reads back whole and each writer's in its order.
#[test]
fn two_writers_at_once_never_interleave_within_a_line() {
    let dir = tempfile::tempdir().expect("temp dir");
    let start = Arc::new(Barrier::new(2));
    let writers: Vec<_> = ["first", "second"]
        .into_iter()
        .map(|writer| {
            let log = in_folder(dir.path(), u64::MAX);
            let start = Arc::clone(&start);
            std::thread::spawn(move || {
                start.wait();
                for number in 0..500 {
                    log.write(&warning(&format!("{writer} writer, line {number}")));
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().expect("the writer ends");
    }

    let text = read(dir.path(), "engine.log");
    for writer in ["first", "second"] {
        let prefix = format!("{TIME} warning: {writer} writer, line ");
        let numbers: Vec<String> = text
            .lines()
            .filter_map(|line| line.strip_prefix(&prefix).map(str::to_owned))
            .collect();
        let expected: Vec<String> = (0..500).map(|number| number.to_string()).collect();
        assert_eq!(numbers, expected, "{writer}");
    }
    assert_eq!(text.lines().count(), 1000);
}
