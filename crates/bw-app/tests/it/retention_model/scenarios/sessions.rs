//! The scenarios of retention_sessions.rs, retention_short_runs.rs,
//! retention_restarts.rs, retention_stood_still.rs, retention_removal.rs,
//! and retention_count.rs: short runs a day apart.

use super::*;

/// Days of `session` seconds each, the steps of `each` run in every one.
fn daily(days_of_it: usize, session: i64, each: &[Step]) -> Vec<Step> {
    let mut steps = Vec::new();
    for day in 0..days_of_it {
        if day > 0 {
            steps.push(next_day(session));
        }
        steps.extend_from_slice(each);
    }
    steps
}

/// retention_short_runs.rs: 13 and 20 minutes a day reach the hold over
/// several sessions and remove a download within three watch cycles.
#[test]
fn thirteen_and_twenty_minutes_a_day() {
    for session in [13, 20] {
        let mut steps = vec![Step::Download];
        steps.extend(daily(24, session * MINUTE, &[minutes(session)]));
        passes(&Sequence {
            seen_lag: Some(DAY),
            stored: vec![7 * DAY + 2 * HOUR, 5 * DAY],
            ..begin(days(7), steps)
        });
    }
}

/// retention_short_runs.rs: a crash loses at most the minute since the
/// last mark.
#[test]
fn crashes_lose_at_most_the_last_minute() {
    let mut steps = vec![Step::Download];
    for _ in 0..8 {
        steps.extend([minutes(14), Step::Run(seconds(30)), crash(DAY - 15 * MINUTE)]);
    }
    passes(&Sequence {
        seen_lag: Some(DAY),
        ..begin(days(2), steps)
    });
}

/// retention_sessions.rs: a download during a watch ages from the hold
/// after; a clock wrong at one start and put right, or reset at every
/// start, is never believed; a start behind the watched reading drops it;
/// items go at the first pass after a restart; an upgrade with no trusted
/// time watches across sessions.
#[test]
fn sessions_with_a_wrong_start() {
    let wrong_once = [
        step_clock(5 * DAY),
        off(DAY, Boot::Kept),
        minutes(2),
        correct(),
        minutes(20),
    ];
    let reset = [off(DAY, Boot::FlatBattery), minutes(3), correct(), minutes(25)];
    for policy in [days(2), Retention::Items(1)] {
        let mut steps = vec![minutes(30), Step::Download];
        steps.extend(wrong_once);
        steps.extend(daily(4, 30 * MINUTE, &reset));
        steps.extend(daily(6, 25 * MINUTE, &[minutes(25), Step::Download]));
        passes(&Sequence {
            seen_lag: None,
            stored: vec![3 * DAY, DAY],
            ..begin(policy, steps)
        });
    }
}

/// retention_restarts.rs: a start a year ahead does not inherit the time
/// watched before it; a clock stepped back early in each run.
#[test]
fn starts_ahead_of_the_watch() {
    let mut steps = daily(3, 15 * MINUTE, &[minutes(15)]);
    steps.extend([
        step_clock(365 * DAY),
        next_day(15 * MINUTE),
        minutes(15),
        Step::Download,
    ]);
    steps.extend([correct(), next_day(15 * MINUTE), hours(2)]);
    let ahead = [
        step_clock(2 * HOUR),
        next_day(30 * MINUTE),
        minutes(1),
        correct(),
        minutes(29),
    ];
    for _ in 0..3 {
        steps.extend(ahead);
    }
    passes(&Sequence {
        seen_lag: Some(DAY),
        stored: vec![2 * DAY, 7 * DAY - HOUR],
        ..begin(days(3), steps)
    });
}

/// retention_stood_still.rs: a clock that stood still while off is
/// watched at every start.
#[test]
fn a_clock_that_stands_still_while_off() {
    let session = [
        minutes(10),
        Step::Download,
        minutes(20),
        off(DAY, Boot::StoodStill),
    ];
    let mut steps = Vec::new();
    for _ in 0..4 {
        steps.extend(session);
    }
    steps.extend([correct(), hours(3)]);
    passes(&begin(days(1), steps));
}

/// retention_removal.rs and retention_count.rs: a job back by Undo while
/// held in step or during a watch; counts as a policy changes, while a
/// clock is watched too.
#[test]
fn undo_and_counts() {
    let steps = vec![
        hours(1),
        Step::Download,
        Step::RemoveAndUndo(0),
        Step::Policy(days(1)),
        step_clock(2 * DAY),
        minutes(10),
        Step::Policy(Retention::Items(1)),
        Step::Policy(days(2)),
        Step::RemoveAndUndo(0),
        hours(2),
        Step::Policy(days(1)),
        off(DAY, Boot::Kept),
        Step::Policy(days(3)),
        Step::Policy(days(1)),
        hours(2),
    ];
    passes(&Sequence {
        stored: vec![3 * DAY, DAY, 2 * HOUR],
        ..begin(Retention::Forever, steps)
    });
}
