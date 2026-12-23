//! A wall clock stepped back while a reading is watched (FEATURES F-3.4):
//! ahead of the lower bound the reading stepped to is watched anew, so the
//! hour watched before the step never counts for it, and no step back
//! makes the time believed any later.

use std::time::Duration;

use bw_core::time::Timestamp;
use bw_core::trusted_time::{LastRead, Reading, Stored, StoredHighest, TrustedTime};

const SEEN: i64 = 1_700_000_000;
/// How far ahead of the time last believed the start reads.
const AHEAD: i64 = 7_200;
const MINUTES: u64 = 82;
/// The running time the readings span, in seconds.
const RAN: i64 = 81 * 60;

/// What the belief stores, and the ageing start it owes, after a reading
/// each minute from a start `AHEAD`, the wall clock stepped back by `step`
/// seconds at minute 20.
fn after_step(step: i64) -> (Option<Timestamp>, Option<Timestamp>) {
    let stored = Stored {
        seen: Some(Timestamp(SEEN)),
        highest: StoredHighest::Absent,
        pending: None,
        ageing: None,
        read: LastRead::Absent,
    };
    let mut belief = TrustedTime::starting_from(stored, Duration::ZERO);
    for minute in 0..MINUTES {
        let shift = if minute >= 20 { step } else { 0 };
        let elapsed = i64::try_from(minute * 60).expect("seconds");
        let reading = Reading {
            wall: Timestamp(SEEN + AHEAD + elapsed - shift),
            at: Duration::from_secs(minute * 60),
        };
        belief.observe(reading, 0);
    }
    let seen = belief.stored(Duration::from_secs(MINUTES * 60)).seen;
    (seen, belief.owed().map(|ageing| ageing.at))
}

/// A step back never raises what is believed, and a hold after it owes no
/// time past the reading stepped to or the lower bound, whichever is later.
#[test]
fn a_step_back_never_raises_what_is_believed() {
    let (seen, _) = after_step(0);
    for step in [60, 120, 121, 600, 3_600, 7_000, 7_080, 7_081, 7_200, 86_400] {
        let (stepped_seen, stepped_owed) = after_step(step);
        assert!(stepped_seen <= seen, "{step}: {stepped_seen:?} after {seen:?}");
        let line = SEEN + AHEAD.max(step) - step + RAN;
        let is_on_line = stepped_owed.is_none_or(|at| at.0 <= line.max(SEEN + RAN));
        assert!(is_on_line, "{step}: owes {stepped_owed:?}");
    }
}

#[test]
fn a_step_back_ahead_of_the_lower_bound_watches_the_reading_stepped_to_anew() {
    let (_, owed) = after_step(600);
    let believed = SEEN + AHEAD - 600 + 20 * 60 + 3_600;
    assert_eq!(owed, Some(Timestamp(believed)), "held an hour after the step");
}

#[test]
fn a_step_back_does_not_count_the_time_watched_before_it() {
    let stored = Stored {
        seen: Some(Timestamp(SEEN)),
        highest: StoredHighest::Absent,
        pending: None,
        ageing: None,
        read: LastRead::Absent,
    };
    let mut belief = TrustedTime::starting_from(stored, Duration::ZERO);
    for minute in 0..=70_u64 {
        let elapsed = i64::try_from(minute * 60).expect("seconds");
        let shift = if minute >= 59 { 600 } else { 0 };
        let reading = Reading {
            wall: Timestamp(SEEN + AHEAD + elapsed - shift),
            at: Duration::from_secs(minute * 60),
        };
        belief.observe(reading, 0);
    }
    assert_eq!(belief.owed(), None, "eleven minutes on the reading stepped to");
}
