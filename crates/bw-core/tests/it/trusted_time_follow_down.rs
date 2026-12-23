//! A wall clock followed down behind the trusted time (FEATURES F-3.4) is
//! held only once it has kept pace for an hour with nothing between: a
//! reading ahead that begins a watch ends the following.

use std::time::Duration;

use bw_core::time::Timestamp;
use bw_core::trusted_time::{LastRead, Reading, Stored, StoredHighest, TrustedTime};

const SEEN: i64 = 1_700_000_000;
const HOUR: i64 = 3_600;
const DAY: i64 = 86_400;

/// The wall time `offset` seconds off the trusted line at `minute`.
fn read(belief: &mut TrustedTime, minute: u64, offset: i64) {
    let elapsed = i64::try_from(minute * 60).expect("seconds");
    let reading = Reading {
        wall: Timestamp(SEEN + elapsed + offset),
        at: Duration::from_secs(minute * 60),
    };
    belief.observe(reading, 0);
}

#[test]
fn a_watch_between_ends_the_following_down() {
    let stored = Stored {
        seen: Some(Timestamp(SEEN)),
        highest: StoredHighest::Absent,
        pending: None,
        ageing: None,
        read: LastRead::Absent,
    };
    let mut belief = TrustedTime::starting_from(stored, Duration::ZERO);
    for minute in 0..=60 {
        read(&mut belief, minute, 0);
    }
    read(&mut belief, 61, -HOUR);
    read(&mut belief, 70, DAY);
    for minute in 80..=125 {
        read(&mut belief, minute, -HOUR);
    }

    let seen = belief.stored(Duration::from_secs(125 * 60)).seen;
    assert_eq!(
        seen,
        Some(Timestamp(SEEN + 125 * 60)),
        "followed down from minute 80, not 61: not held yet"
    );
}
