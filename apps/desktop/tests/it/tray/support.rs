//! What the tray tests share: jobs as the engine words them, and the menu as lines.

use bitwire_desktop::tray::face::{Action, Engine, Entry, Face, Link, face};
use bitwire_desktop::tray::jobs::{Applied, Jobs};
use bitwire_desktop::tray::limits::Limits;
use bitwire_desktop::tray::plugins::Listed;
use bw_core::api::Request;
use bw_core::api::job::JobView;
use serde_json::{Value, json};

pub const NOW: i64 = 1_000_000;

pub fn job(id: &str, state: &str, more: Value) -> Value {
    let mut job = json!({
        "id": id, "queue": "main", "name": format!("{id}.zip"), "input": "https://example.com/a",
        "state": state, "completedBytes": 0, "createdAt": 1, "conflict": "rename", "directory": "/downloads",
        "category": "other", "isCategoryChosen": false,
    });
    job.as_object_mut()
        .expect("object")
        .extend(more.as_object().expect("object").clone());
    job
}

pub fn jobs(list: &[Value]) -> Jobs {
    let mut jobs = Jobs::default();
    jobs.load(views(list));
    jobs
}

pub fn views(list: &[Value]) -> Vec<JobView> {
    list.iter()
        .map(|job| serde_json::from_value(job.clone()).expect("job"))
        .collect()
}

pub fn send(jobs: &mut Jobs, method: &str, params: Value) -> Applied {
    let event = json!({ "jsonrpc": "2.0", "method": method, "params": params });
    jobs.apply(&serde_json::from_value::<Request>(event).expect("event"))
}

pub fn state(jobs: &mut Jobs, previous: &str, job: &Value) {
    let params = json!({ "seq": 1, "id": job["id"], "name": job["name"], "previous": previous, "current": job["state"], "job": job });
    assert_eq!(send(jobs, "job.state", params), Applied::Done);
}

pub static NO_PLUGINS: Listed = Listed::none();

pub fn engine<'a>(link: Link, limits: &'a Limits) -> Engine<'a> {
    with_plugins(link, limits, &NO_PLUGINS)
}

pub fn with_plugins<'a>(link: Link, limits: &'a Limits, plugins: &'a Listed) -> Engine<'a> {
    Engine {
        link,
        limits,
        plugins,
    }
}

pub fn shown(jobs: &Jobs) -> Face {
    face(jobs, &engine(Link::Connected, &Limits::default()), NOW)
}

/// Top-level lines, "-" for separators, "x" before what can't be chosen.
/// The whole menu of a connected engine with nothing downloading and no plugin action, line by line.
pub const IDLE_MENU: [&str; 11] = [
    "x No active downloads",
    "-",
    "Add download…",
    "x Pause all",
    "Speed limit >",
    "Recent downloads >",
    "-",
    "Open Bitwire",
    "Settings…",
    "-",
    "Quit Bitwire",
];

pub fn lines(face: &Face) -> Vec<String> {
    face.menu
        .iter()
        .map(|entry| match entry {
            Entry::Item {
                text,
                action: Some(_),
            } => text.clone(),
            Entry::Item { text, action: None } => format!("x {text}"),
            Entry::Check { text, .. } => text.clone(),
            Entry::Submenu { text, .. } => format!("{text} >"),
            Entry::Separator => "-".into(),
        })
        .collect()
}

pub fn has(face: &Face, wanted: &Action) -> bool {
    face.menu
        .iter()
        .any(|entry| matches!(entry, Entry::Item { action: Some(action), .. } if action == wanted))
}
