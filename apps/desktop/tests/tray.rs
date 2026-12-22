//! What the tray shows, from the engine events it receives.

use bitwire_desktop::tray::face::{
    Action, COMPLETED_VIEW, DOWNLOADING_VIEW, Engine, Entry, FAILED_VIEW, Face, Glyph, Link, Mood, Progress,
    face,
};
use bitwire_desktop::tray::jobs::{Applied, Jobs};
use bitwire_desktop::tray::limits::Limits;
use bitwire_desktop::tray::text;
use bw_core::api::Request;
use bw_core::api::job::JobView;
use serde_json::{Value, json};

const NOW: i64 = 1_000_000;

fn job(id: &str, state: &str, more: Value) -> Value {
    let mut job = json!({
        "id": id, "queue": "main", "name": format!("{id}.zip"), "input": "https://example.com/a",
        "state": state, "completedBytes": 0, "createdAt": 1, "directory": "/downloads",
    });
    job.as_object_mut()
        .expect("object")
        .extend(more.as_object().expect("object").clone());
    job
}

fn jobs(list: &[Value]) -> Jobs {
    let mut jobs = Jobs::default();
    jobs.load(views(list));
    jobs
}

fn views(list: &[Value]) -> Vec<JobView> {
    list.iter()
        .map(|job| serde_json::from_value(job.clone()).expect("job"))
        .collect()
}

fn send(jobs: &mut Jobs, method: &str, params: Value) -> Applied {
    let event = json!({ "jsonrpc": "2.0", "method": method, "params": params });
    jobs.apply(&serde_json::from_value::<Request>(event).expect("event"))
}

fn state(jobs: &mut Jobs, previous: &str, job: &Value) {
    let params = json!({ "seq": 1, "id": job["id"], "previous": previous, "job": job });
    assert_eq!(send(jobs, "job.state", params), Applied::Done);
}

fn engine<'a>(link: Link, limits: &'a Limits) -> Engine<'a> {
    Engine { link, limits }
}

fn shown(jobs: &Jobs) -> Face {
    face(jobs, &engine(Link::Connected, &Limits::default()), NOW)
}

/// Top-level lines, "-" for separators, "x" before what can't be chosen.
fn lines(face: &Face) -> Vec<String> {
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

fn has(face: &Face, wanted: &Action) -> bool {
    face.menu
        .iter()
        .any(|entry| matches!(entry, Entry::Item { action: Some(action), .. } if action == wanted))
}

#[test]
fn rests_when_nothing_downloads() {
    let face = shown(&Jobs::default());

    assert_eq!(face.glyph, Glyph::Idle);
    assert_eq!(face.progress, None);
    assert_eq!(
        lines(&face),
        [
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
        ]
    );
}

#[test]
fn lists_active_jobs_with_the_latest_start_first() {
    let mut jobs = jobs(&[
        job("one", "active", json!({ "totalBytes": 1000 })),
        job("two", "queued", json!({})),
    ]);
    state(&mut jobs, "queued", &job("two", "active", json!({})));
    let moved = json!({ "seq": 2, "jobs": [
        { "id": "one", "completedBytes": 420, "totalBytes": 1000, "bytesPerSecond": 2, "connections": 4 },
        { "id": "two", "completedBytes": 7, "bytesPerSecond": 1, "connections": 1 },
    ] });
    send(&mut jobs, "job.progress", moved);

    let face = shown(&jobs);

    assert_eq!(face.glyph, Glyph::Downloading);
    assert_eq!(face.status, "↓ 3 B/s · 2 active");
    assert_eq!(lines(&face)[1..3], ["two.zip — 7 B", "one.zip — 42% · 5 min"]);
    assert_eq!(
        face.progress,
        Some(Progress {
            percent: 42,
            mood: Mood::Normal
        })
    );
    assert!(has(&face, &Action::ShowJob("one".into())) && has(&face, &Action::StopAndQuit));
}

#[test]
fn lists_five_jobs_and_counts_the_rest() {
    let many: Vec<_> = (0..7)
        .map(|id| job(&id.to_string(), "active", json!({})))
        .collect();

    let lines = lines(&shown(&jobs(&many)));

    assert_eq!(lines[5..8], ["2.zip — 0 B", "2 more…", "-"]);
}

#[test]
fn offers_resume_all_though_one_job_was_paused_by_itself() {
    let held = job(
        "held",
        "paused",
        json!({ "pausedReason": "all", "totalBytes": 10, "completedBytes": 5 }),
    );
    let alone = job("alone", "paused", json!({ "pausedReason": "user" }));
    let mut jobs = jobs(&[held, alone.clone()]);

    let face = shown(&jobs);
    assert_eq!(face.glyph, Glyph::Paused);
    assert_eq!(
        face.progress,
        Some(Progress {
            percent: 50,
            mood: Mood::Paused
        })
    );
    assert!(has(&face, &Action::ResumeAll));

    send(&mut jobs, "job.removed", json!({ "seq": 1, "id": "held" }));
    let face = shown(&jobs);
    assert_eq!(face.glyph, Glyph::Idle);
    assert!(!has(&face, &Action::ResumeAll) && !has(&face, &Action::PauseAll));
}

#[test]
fn counts_failures_until_they_are_seen() {
    let old = job("old", "failed", json!({}));
    let mut jobs = jobs(&[old.clone(), job("new", "active", json!({}))]);
    assert_eq!(jobs.unseen_failures(), 0, "failed before Bitwire opened");

    state(&mut jobs, "active", &job("new", "failed", json!({})));
    let face = shown(&jobs);
    assert!(lines(&face).contains(&"1 failed download".into()));
    assert_eq!(
        face.progress,
        Some(Progress {
            percent: 100,
            mood: Mood::Error
        })
    );

    jobs.mark_seen();
    assert_eq!(shown(&jobs).unseen_failures, 0);
}

#[test]
fn a_retried_or_removed_failure_no_longer_counts() {
    let mut jobs = jobs(&[job("one", "active", json!({})), job("two", "active", json!({}))]);
    state(&mut jobs, "active", &job("one", "failed", json!({})));
    state(&mut jobs, "active", &job("two", "failed", json!({})));

    state(&mut jobs, "failed", &job("one", "queued", json!({})));
    assert_eq!(jobs.unseen_failures(), 1);
    send(&mut jobs, "job.removed", json!({ "seq": 1, "id": "two" }));
    assert_eq!(jobs.unseen_failures(), 0);
}

#[test]
fn a_failure_during_missed_events_still_counts() {
    let mut jobs = jobs(&[job("one", "active", json!({}))]);
    assert_eq!(
        send(&mut jobs, "events.resync", json!({ "seq": 9 })),
        Applied::Reload
    );

    jobs.load(views(&[
        job("one", "failed", json!({})),
        job("old", "failed", json!({})),
    ]));

    assert_eq!(jobs.unseen_failures(), 1);
}

#[test]
fn lists_the_latest_finished_downloads() {
    let done: Vec<_> = (0..7)
        .map(|id| {
            job(
                &id.to_string(),
                "complete",
                json!({ "completedAt": NOW - 60 * id }),
            )
        })
        .collect();
    let face = shown(&jobs(&done));

    let Some(Entry::Submenu { entries, .. }) = face
        .menu
        .iter()
        .find(|entry| matches!(entry, Entry::Submenu { text, .. } if text == "Recent downloads"))
    else {
        panic!("no submenu");
    };

    let Entry::Submenu {
        text,
        entries: choices,
    } = &entries[1]
    else {
        panic!("no submenu")
    };
    assert_eq!(text, "1.zip · 1 min ago");
    assert_eq!(
        choices[1],
        Entry::Item {
            text: "Reveal".into(),
            action: Some(Action::RevealFile("1".into()))
        }
    );
    assert_eq!(entries.len(), 7, "five, a separator, and Show all");
}

#[test]
fn offers_a_restart_once_the_engine_stopped() {
    let face = face(
        &jobs(&[job("one", "active", json!({}))]),
        &engine(Link::Stopped, &Limits::default()),
        NOW,
    );

    assert_eq!(face.glyph, Glyph::Disconnected);
    assert_eq!(lines(&face)[..3], ["x The engine stopped", "Restart engine", "-"]);
    assert!(!has(&face, &Action::PauseAll) && !has(&face, &Action::Add));
}

#[test]
fn writes_sizes_times_and_names_like_the_job_list() {
    assert_eq!(text::size(24_300_000, 1000), "24.3 MB");
    assert_eq!(text::size(1_048_576, 1024), "1.0 MB");
    assert_eq!(text::size(999, 1000), "999 B");
    assert_eq!(text::percent(999, 1000), Some(99));
    assert_eq!(text::ago(0, 86_400 * 3), "3 d ago");
    let long = text::short_name(&format!("{}.tar.gz", "é".repeat(60)));
    assert_eq!(long.chars().count(), 40);
    assert!(long.contains('…') && long.ends_with(".tar.gz"));
    let view = views(&[job(
        "a",
        "active",
        json!({ "totalBytes": 7_200_000, "completedBytes": 0 }),
    )]);
    assert_eq!(text::progress(&view[0], 1000, 1000), "0% · 2 h 0 min");
    assert_eq!(text::progress(&view[0], 0, 1000), "0%");
}

#[test]
fn opens_the_views_its_items_name() {
    let many: Vec<_> = (0..7)
        .map(|id| job(&id.to_string(), "active", json!({})))
        .collect();
    assert!(has(&shown(&jobs(&many)), &Action::ShowView(DOWNLOADING_VIEW)));

    let mut failing = jobs(&[job("new", "active", json!({}))]);
    state(&mut failing, "active", &job("new", "failed", json!({})));
    assert!(has(&shown(&failing), &Action::ShowView(FAILED_VIEW)));

    let done = jobs(&[job("one", "complete", json!({ "completedAt": NOW }))]);
    let face = shown(&done);
    let Some(Entry::Submenu { entries, .. }) = face
        .menu
        .iter()
        .find(|entry| matches!(entry, Entry::Submenu { text, .. } if text == "Recent downloads"))
    else {
        panic!("no submenu");
    };
    assert!(entries.iter().any(|entry| matches!(
        entry,
        Entry::Item { action: Some(Action::ShowView(view)), .. } if *view == COMPLETED_VIEW
    )));
}
