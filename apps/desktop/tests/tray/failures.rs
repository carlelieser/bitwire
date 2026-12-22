//! Failures the tray counts until they are seen.

use bitwire_desktop::tray::face::{Mood, Progress};
use bitwire_desktop::tray::jobs::Applied;
use serde_json::json;

use crate::support::{job, jobs, lines, send, shown, state, views};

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
