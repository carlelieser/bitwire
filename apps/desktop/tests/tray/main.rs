//! What the tray shows, from the engine events it receives.

mod failures;
mod plugin_text;
mod plugins;
mod support;

use bitwire_desktop::tray::face::{
    Action, COMPLETED_VIEW, DOWNLOADING_VIEW, Entry, FAILED_VIEW, Glyph, Link, Mood, Progress, face,
};
use bitwire_desktop::tray::jobs::Jobs;
use bitwire_desktop::tray::limits::Limits;
use bitwire_desktop::tray::text;
use serde_json::json;
use support::{NOW, engine, has, job, jobs, lines, send, shown, state, views};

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
fn disables_open_and_reveal_for_a_download_whose_file_another_one_replaced() {
    let done = [
        job("own", "complete", json!({ "completedAt": NOW - 60 })),
        job(
            "replaced",
            "complete",
            json!({ "completedAt": NOW - 30, "fileReplaced": true }),
        ),
    ];
    let face = shown(&jobs(&done));

    let Some(Entry::Submenu { entries, .. }) = face
        .menu
        .iter()
        .find(|entry| matches!(entry, Entry::Submenu { text, .. } if text == "Recent downloads"))
    else {
        panic!("no submenu");
    };
    let choices = |name: &str| {
        entries.iter().find_map(|entry| match entry {
            Entry::Submenu { text, entries } if text.starts_with(name) => Some(entries.clone()),
            _ => None,
        })
    };

    let item = |text: &str, action: Option<Action>| Entry::Item {
        text: text.into(),
        action,
    };
    assert_eq!(
        choices("replaced.zip"),
        Some(vec![item("Open", None), item("Reveal", None)])
    );
    assert_eq!(
        choices("own.zip"),
        Some(vec![
            item("Open", Some(Action::OpenFile("own".into()))),
            item("Reveal", Some(Action::RevealFile("own".into()))),
        ])
    );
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
