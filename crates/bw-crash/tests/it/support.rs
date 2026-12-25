//! A data folder, a clock the test sets, a hook before ours that counts
//! its calls, and a panic on a thread.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use bw_core::time::Timestamp;
use bw_crash::{Channel, Process, Report, Reports, Switch};
use serde_json::Value;

/// A data folder as the engine's start leaves it: the user's, owner-only,
/// so a client writes in it (#553).
pub fn data_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("data folder");
    #[cfg(unix)]
    std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .expect("owner-only");
    dir
}

/// Makes the data folder `path` as the engine's start does: owner-only.
pub fn make_data_folder(path: &Path) {
    std::fs::create_dir(path).expect("the engine makes it");
    #[cfg(unix)]
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).expect("owner-only");
}

/// The calls of the hook installed before ours, in this test's process.
static PREVIOUS_CALLS: AtomicUsize = AtomicUsize::new(0);

/// The second the next report is written at.
#[derive(Clone, Default)]
pub struct Clock(Arc<AtomicI64>);

impl Clock {
    pub fn set(&self, seconds: i64) {
        self.0.store(seconds, Ordering::SeqCst);
    }
}

/// The engine's hook installed over `data_dir`, timed by the clock, over a
/// hook that counts its calls and then writes the panic as the default
/// one does, so a failing assertion is still shown.
pub fn installed(data_dir: &Path) -> (Reports, Switch, Clock) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        PREVIOUS_CALLS.fetch_add(1, Ordering::SeqCst);
        default(info);
    }));
    let clock = Clock::default();
    let read = clock.clone();
    let reports = Reports::in_data_dir(data_dir);
    let wall = Arc::new(move || Timestamp(read.0.load(Ordering::SeqCst)));
    let switch = bw_crash::install(reports.clone(), Process::Engine, wall);
    (reports, switch, clock)
}

/// How many times the hook before ours ran.
pub fn previous_calls() -> usize {
    PREVIOUS_CALLS.load(Ordering::SeqCst)
}

/// Panics with `message` on a thread of its own, and returns the line of
/// the panic.
pub fn panic_with(message: &str) -> u32 {
    let message = message.to_owned();
    let line = line!() + 1;
    let failed = std::thread::spawn(move || panic!("{message}")).join();
    assert!(failed.is_err(), "the thread panicked");
    line
}

/// Runs `body` on a thread of its own, which ends when it returns.
pub fn on_thread(body: impl FnOnce() + Send + 'static) {
    let ended = std::thread::spawn(body).join();
    assert!(ended.is_err(), "the thread panicked");
}

/// The only report saved, as text.
pub fn only_report(reports: &Reports) -> String {
    let saved = reports.list().expect("list the reports");
    assert_eq!(saved.len(), 1, "{saved:?}");
    reports.text(&saved[0]).expect("read the report")
}

/// The only report saved.
pub fn the_report(reports: &Reports) -> Report {
    serde_json::from_str(&only_report(reports)).expect("a report")
}

/// A report of `process`, as the writer is given one.
pub fn report_of(process: Process) -> Report {
    Report {
        version: "1.2.0".to_owned(),
        channel: Channel::Stable,
        os: "linux".to_owned(),
        os_version: None,
        arch: "x86_64".to_owned(),
        process,
        fatal: true,
        location: None,
        backtrace: Vec::new(),
    }
}

/// The reports of `data_dir`, this run's lock held there from 1970 on, as
/// the hook holds it once installed.
pub fn held(data_dir: &Path) -> Reports {
    let reports = Reports::in_data_dir(data_dir);
    reports.hold_run(Timestamp(0)).expect("the run's lock");
    reports
}

/// The name of this process's report of `seconds` that took name
/// `counter`.
pub fn ours(seconds: i64, counter: u64) -> String {
    format!("{seconds}-{}-{counter}.json", std::process::id())
}

/// Puts in `folder` a report another run wrote at `seconds`, as process 1,
/// which no test is.
pub fn from_an_earlier_run(folder: &Path, seconds: i64) {
    of_process(folder, 1, seconds);
}

/// Puts in `folder` a report process `pid` wrote at `seconds`, as its
/// first.
pub fn of_process(folder: &Path, pid: u32, seconds: i64) {
    std::fs::create_dir_all(folder).expect("folder");
    let text = serde_json::to_string(&report_of(Process::Engine)).expect("JSON");
    std::fs::write(folder.join(format!("{seconds}-{pid}-0.json")), text).expect("write");
}

/// The names in `folder`, sorted, runs' locks aside.
pub fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("read the folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| !name.ends_with(".lock"))
        .collect();
    names.sort_unstable();
    names
}

/// Each report saved, as listed: its second and whether it is fatal.
pub fn fatal_by_time(reports: &Reports) -> Vec<(i64, bool)> {
    let saved = reports.list().expect("list the reports");
    saved
        .iter()
        .map(|saved| {
            let text = reports.text(saved).expect("read the report");
            let report: Report = serde_json::from_str(&text).expect("a report");
            (saved.time.0, report.fatal)
        })
        .collect()
}

/// Every string a JSON value holds, its keys included, as they read once
/// parsed: a `\` is one, not the two the text escapes it as.
pub fn strings(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text.as_str()],
        Value::Array(items) => items.iter().flat_map(strings).collect(),
        Value::Object(fields) => fields
            .iter()
            .flat_map(|(key, value)| std::iter::once(key.as_str()).chain(strings(value)))
            .collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) => Vec::new(),
    }
}

/// An object's keys, sorted.
pub fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}
