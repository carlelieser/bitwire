//! A wall clock stepped back while a reading is watched (FEATURES F-3.4):
//! ahead of the lower bound the watch goes on, and no step back makes the
//! time believed or the ageing start a hold owes any later.

use std::time::Duration;

use bw_core::time::Timestamp;
use bw_core::trusted_time::{Reading, Stored, TrustedTime};

const SEEN: i64 = 1_700_000_000;
/// How far ahead of the time last believed the start reads.
const AHEAD: i64 = 7_200;
const MINUTES: u64 = 62;

/// What the belief stores, and the ageing start it owes, after a reading
/// each minute from a start `AHEAD`, the wall clock stepped back by `step`
/// seconds at minute 20.
fn after_step(step: i64) -> (Option<Timestamp>, Option<Timestamp>) {
    let stored = Stored {
        seen: Some(Timestamp(SEEN)),
        highest: None,
        pending: None,
        ageing: None,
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

#[test]
fn a_step_back_never_raises_what_is_believed() {
    let (seen, owed) = after_step(0);
    for step in [60, 120, 121, 600, 3_600, 7_000, 7_080, 7_081, 7_200, 86_400] {
        let (stepped_seen, stepped_owed) = after_step(step);
        assert!(stepped_seen <= seen, "{step}: {stepped_seen:?} after {seen:?}");
        assert!(stepped_owed <= owed, "{step}: {stepped_owed:?} after {owed:?}");
    }
}

#[test]
fn a_step_back_ahead_of_the_lower_bound_keeps_the_watch() {
    let (_, owed) = after_step(600);
    let believed = SEEN + AHEAD - 600 + 3_600;
    assert_eq!(owed, Some(Timestamp(believed)), "held at the hour");
}
