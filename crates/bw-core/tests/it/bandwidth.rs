use std::num::NonZeroU64;
use std::time::{Duration, Instant};

use bw_core::bandwidth::{Bucket, idle_credit, piece};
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

/// Like [`passed_within`], but the reader sleeps whole milliseconds, as a
/// timer does, and wakes `late` after that.
fn passed_waking_on_a_timer(bucket: &mut Bucket, start: Instant, late: Duration) -> u64 {
    let (mut now, mut passed) = (start, 0);
    loop {
        let size = piece(bucket.rate().expect("limited"));
        let position = bucket.reserve(size, now).expect("limited");
        let ready = bucket.ready_at(position).expect("limited");
        if ready > now {
            let millis = (ready - start).as_nanos().div_ceil(1_000_000);
            let millis = u64::try_from(millis).expect("within the window");
            now = start + Duration::from_millis(millis) + late;
        }
        if now > start + WINDOW {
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
fn a_reader_woken_on_whole_milliseconds_gets_the_rate_up_to_100_gb_per_second() {
    for bytes_per_second in [
        1_000,
        64_000,
        10_000_000,
        65_000_000,
        1_000_000_000,
        100_000_000_000,
    ] {
        let start = origin();
        let mut bucket = Bucket::new(rate(bytes_per_second), start);

        let passed = passed_waking_on_a_timer(&mut bucket, start, Duration::ZERO);

        assert_held(passed, bytes_per_second, WINDOW);
    }
}

#[test]
fn a_reader_that_wakes_15_ms_late_loses_nothing() {
    for bytes_per_second in [10_000_000, 1_000_000_000] {
        let start = origin();
        let mut bucket = Bucket::new(rate(bytes_per_second), start);

        let passed = passed_waking_on_a_timer(&mut bucket, start, Duration::from_millis(15));

        assert_held(passed, bytes_per_second, WINDOW);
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
fn a_rate_change_drops_what_was_reserved_and_not_earned() {
    let start = origin();
    let mut bucket = Bucket::new(rate(1_000), start);
    bucket.reserve(1_000, start).expect("limited");
    let before = bucket.version();

    let changed = start + Duration::from_millis(500);
    bucket.set_rate(rate(2_000), changed);
    let position = bucket.reserve(1_000, changed).expect("limited");

    assert_ne!(
        bucket.version(),
        before,
        "the old reservation's holder sees it dropped"
    );
    assert_eq!(
        bucket.ready_at(position),
        Some(start + Duration::from_secs(1)),
        "500 bytes were earned; a new 1,000 takes 500 ms at the new rate, after nothing else"
    );
}

#[test]
fn an_unlimited_bucket_holds_nothing_back_and_owes_nothing_once_limited() {
    let start = origin();
    let mut bucket = Bucket::new(rate(1_000), start);
    bucket.reserve(10_000, start).expect("limited");

    bucket.set_rate(None, start);
    assert_eq!(bucket.reserve(10_000, start), None);

    bucket.set_rate(rate(1_000), start);
    let position = bucket.reserve(1_000, start).expect("limited");
    assert_eq!(
        bucket.ready_at(position),
        Some(start + Duration::from_secs(1)),
        "bytes reserved before are not waited for again"
    );
}

#[test]
fn an_idle_fast_bucket_keeps_20_ms_of_its_rate() {
    let start = origin();
    let fast = rate(1_000_000_000).expect("nonzero");
    let mut bucket = Bucket::new(Some(fast), start);
    let later = start + Duration::from_secs(60);

    let credit = bucket.reserve(20_000_000, later).expect("limited");
    let beyond = bucket.reserve(1_000_000, later).expect("limited");

    assert_eq!(idle_credit(fast), 20_000_000);
    assert_eq!(bucket.ready_at(credit), Some(later));
    assert_eq!(bucket.ready_at(beyond), Some(later + Duration::from_millis(1)));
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
fn pieces_are_a_quarter_second_at_low_rates_and_64_kib_or_a_millisecond_at_most() {
    assert_eq!(piece(NonZeroU64::new(1_000).expect("nonzero")), 250);
    assert_eq!(piece(NonZeroU64::new(1).expect("nonzero")), 1);
    assert_eq!(piece(NonZeroU64::new(10_000_000).expect("nonzero")), 64 * 1024);
    assert_eq!(piece(NonZeroU64::new(1_000_000_000).expect("nonzero")), 1_000_000);
    assert_eq!(
        piece(NonZeroU64::new(100_000_000_000).expect("nonzero")),
        100_000_000
    );
}
