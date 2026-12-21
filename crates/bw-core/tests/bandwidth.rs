use std::num::NonZeroU64;
use std::time::{Duration, Instant};

use bw_core::bandwidth::{Bucket, piece};
use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use bw_testkit::fakes::FakeClock;

const WINDOW: Duration = Duration::from_secs(30);

fn origin() -> Instant {
    FakeClock::new(Timestamp(0)).now()
}

fn rate(bytes_per_second: u64) -> Option<NonZeroU64> {
    NonZeroU64::new(bytes_per_second)
}

/// The bytes a reader that asks for the next piece as soon as one passes
/// gets through between `start` and the end of `window`.
fn passed_within(bucket: &mut Bucket, start: Instant, window: Duration) -> u64 {
    let (mut now, mut passed) = (start, 0);
    loop {
        let size = piece(bucket.rate().expect("limited"));
        let position = bucket.reserve(size, now).expect("limited");
        now = now.max(bucket.ready_at(position).expect("limited"));
        if now > start + window {
            return passed;
        }
        passed += size;
    }
}

/// F-2.4: within 3% of the limit over 30 s.
fn assert_held(passed: u64, bytes_per_second: u64, window: Duration) {
    let expected = u128::from(bytes_per_second) * window.as_millis() / 1_000;
    let off = u128::from(passed).abs_diff(expected);
    assert!(
        off * 100 <= expected * 3,
        "{passed} bytes passed in {window:?} at {bytes_per_second} B/s"
    );
}

#[test]
fn a_reader_gets_the_rate_over_a_window_at_any_limit() {
    for bytes_per_second in [1_000, 64_000, 10_000_000, 1_000_000_000] {
        let start = origin();
        let mut bucket = Bucket::new(rate(bytes_per_second), start);

        assert_held(
            passed_within(&mut bucket, start, WINDOW),
            bytes_per_second,
            WINDOW,
        );
    }
}

#[test]
fn a_new_rate_applies_from_the_change_on() {
    let start = origin();
    let mut bucket = Bucket::new(rate(10_000_000), start);
    passed_within(&mut bucket, start, Duration::from_secs(10));
    let changed = start + Duration::from_secs(10);

    bucket.set_rate(rate(1_000_000), changed);

    assert_held(passed_within(&mut bucket, changed, WINDOW), 1_000_000, WINDOW);
}

#[test]
fn a_waiting_reservation_waits_at_the_new_rate_for_what_is_still_owed() {
    let start = origin();
    let mut bucket = Bucket::new(rate(1_000), start);
    let position = bucket.reserve(1_000, start).expect("limited");
    assert_eq!(bucket.ready_at(position), Some(start + Duration::from_secs(1)));

    bucket.set_rate(rate(2_000), start + Duration::from_millis(500));

    assert_eq!(
        bucket.ready_at(position),
        Some(start + Duration::from_millis(750)),
        "500 bytes were earned; the other 500 take 250 ms at the new rate"
    );
}

#[test]
fn an_unlimited_bucket_holds_nothing_back_and_owes_nothing_once_limited() {
    let start = origin();
    let mut bucket = Bucket::new(rate(1_000), start);
    let position = bucket.reserve(10_000, start).expect("limited");

    bucket.set_rate(None, start);
    assert_eq!(bucket.reserve(10_000, start), None);
    assert_eq!(bucket.ready_at(position), None);

    bucket.set_rate(rate(1_000), start);
    let ready = bucket.ready_at(position).expect("limited");
    assert!(ready <= start, "bytes reserved before are not waited for again");
}

#[test]
fn an_idle_bucket_lets_one_piece_through_at_once_and_no_more() {
    let start = origin();
    let mut bucket = Bucket::new(rate(1_000), start);
    let later = start + Duration::from_secs(60);
    let size = piece(rate(1_000).expect("nonzero"));

    let first = bucket.reserve(size, later).expect("limited");
    let second = bucket.reserve(size, later).expect("limited");

    assert_eq!(bucket.ready_at(first), Some(later));
    assert_eq!(bucket.ready_at(second), Some(later + Duration::from_millis(250)));
}

#[test]
fn pieces_are_a_quarter_second_at_low_rates_and_at_most_64_kib() {
    assert_eq!(piece(NonZeroU64::new(1_000).expect("nonzero")), 250);
    assert_eq!(piece(NonZeroU64::new(1).expect("nonzero")), 1);
    assert_eq!(piece(NonZeroU64::new(10_000_000).expect("nonzero")), 64 * 1024);
}
