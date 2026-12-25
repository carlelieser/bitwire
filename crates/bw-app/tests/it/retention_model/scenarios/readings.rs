use super::super::bar::SLACK;
use super::*;
use crate::support::history::EVERY;

#[test]
fn a_start_behind_a_reading_a_download_took_is_never_believed_in_its_run() {
    passes(&begin(
        days(1),
        vec![
            hours(2),
            Step::Download,
            hours(2),
            step_clock(21 * DAY),
            Step::Download,
            step_clock(-7 * DAY),
            crash(10 * MINUTE),
            minutes(85),
        ],
    ));
}

#[test]
fn a_run_behind_the_last_costs_it_the_time_off_and_the_next_hour() {
    let removals = passes(&begin(
        days(1),
        vec![
            hours(2),
            step_clock(5 * DAY),
            minutes(20),
            off(10 * MINUTE, Boot::Ahead(0)),
            minutes(5),
            Step::Download,
            hours(2),
            off(HOUR, Boot::Kept),
            hours(27),
        ],
    ));
    let download = removal(&removals, 1).expect("the download is removed");
    let late = download.at - download.origin - DAY;
    let expected = 2 * HOUR + HOUR + HOUR;
    let pass = i64::try_from(EVERY.as_secs()).expect("seconds");
    assert!(
        (expected - SLACK..=expected + pass + SLACK).contains(&late),
        "the download went {late}s after it was due, not about {expected}s"
    );
}

#[test]
fn a_clock_stuck_ahead_is_believed_an_hour_into_the_start_after_one_behind() {
    let removals = passes(&Sequence {
        seen_lag: Some(DAY),
        ..begin(
            days(1),
            vec![
                hours(2),
                Step::Download,
                hours(2),
                step_clock(21 * DAY),
                off(10 * MINUTE, Boot::Ahead(14 * DAY)),
                minutes(85),
                off(10 * MINUTE, Boot::Kept),
                hours(2),
            ],
        )
    });
    let download = removal(&removals, 1).expect("the download is removed");
    let held = 2 * HOUR + 10 * MINUTE + 85 * MINUTE + 10 * MINUTE + HOUR;
    let at = download.at - download.origin;
    assert!(
        (held..=held + SLACK).contains(&at),
        "the download went {at}s after it completed, not at the hold {held}s after"
    );
}

#[test]
fn a_clock_believed_ahead_and_set_right_allows_nothing_after() {
    passes(&begin(
        days(1),
        vec![
            hours(2),
            Step::Download,
            step_clock(12 * HOUR),
            hours(2),
            correct(),
            hours(23),
        ],
    ));
}
