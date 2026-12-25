use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use bw_core::time::Timestamp;
use bw_crash::{Channel, Process, Report, Reports, Switch};
use serde_json::Value;

/// Owner-only, so a client writes in it.
pub fn data_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("data folder");
    #[cfg(unix)]
    std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .expect("owner-only");
    dir
}

pub fn make_data_folder(path: &Path) {
    std::fs::create_dir(path).expect("the engine makes it");
    #[cfg(unix)]
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).expect("owner-only");
}

static PREVIOUS_CALLS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Default)]
pub struct Clock(Arc<AtomicI64>);

impl Clock {
    pub fn set(&self, seconds: i64) {
        self.0.store(seconds, Ordering::SeqCst);
    }
}

/// The hook before ours writes the panic as the default one does, so a
/// failing assertion is still shown.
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

pub fn previous_calls() -> usize {
    PREVIOUS_CALLS.load(Ordering::SeqCst)
}

pub fn panic_with(message: &str) -> u32 {
    let message = message.to_owned();
    let line = line!() + 1;
    let failed = std::thread::spawn(move || panic!("{message}")).join();
    assert!(failed.is_err(), "the thread panicked");
    line
}

pub fn on_thread(body: impl FnOnce() + Send + 'static) {
    let ended = std::thread::spawn(body).join();
    assert!(ended.is_err(), "the thread panicked");
}

pub fn only_report(reports: &Reports) -> String {
    let saved = reports.list().expect("list the reports");
    assert_eq!(saved.len(), 1, "{saved:?}");
    reports.text(&saved[0]).expect("read the report")
}

pub fn the_report(reports: &Reports) -> Report {
    serde_json::from_str(&only_report(reports)).expect("a report")
}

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

pub fn held(data_dir: &Path) -> Reports {
    let reports = Reports::in_data_dir(data_dir);
    reports.hold_run(Timestamp(0)).expect("the run's lock");
    reports
}

pub fn ours(seconds: i64, counter: u64) -> String {
    format!("{seconds}-{}-{counter}.json", std::process::id())
}

/// Written as process 1, which no test is.
pub fn from_an_earlier_run(folder: &Path, seconds: i64) {
    of_process(folder, 1, seconds);
}

pub fn of_process(folder: &Path, pid: u32, seconds: i64) {
    std::fs::create_dir_all(folder).expect("folder");
    let text = serde_json::to_string(&report_of(Process::Engine)).expect("JSON");
    std::fs::write(folder.join(format!("{seconds}-{pid}-0.json")), text).expect("write");
}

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

/// As they read once parsed: a `\` is one, not the two the text escapes it
/// as.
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
