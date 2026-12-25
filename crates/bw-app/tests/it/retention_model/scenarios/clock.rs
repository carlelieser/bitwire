use super::*;

#[test]
fn days_items_and_forever_by_the_true_time() {
    let downloads = || vec![Step::Download, minutes(20), Step::Download, Step::Download];
    for policy in [days(1), Retention::Items(2), Retention::Forever] {
        let mut steps = downloads();
        steps.extend([
            hours(25),
            Step::Policy(days(1)),
            Step::Policy(Retention::Items(1)),
            hours(1),
        ]);
        passes(&Sequence {
            stored: vec![2 * DAY, 3 * HOUR],
            ..begin(policy, steps)
        });
    }
}

#[test]
fn time_asleep_counts_toward_age() {
    let mut steps = vec![hours(1), Step::Download, asleep(2 * DAY), minutes(20)];
    for _ in 0..4 {
        steps.extend([asleep(DAY - 20 * MINUTE), minutes(20), Step::Download]);
    }
    passes(&begin(days(2), steps));
}

#[test]
fn glitches_and_jumps_while_running() {
    let steps = vec![
        hours(1),
        Step::Download,
        step_clock(-3 * DAY),
        minutes(15),
        correct(),
        minutes(15),
        step_clock(400 * DAY),
        minutes(30),
        correct(),
        hours(2),
        step_clock(30 * DAY),
        hours(2),
    ];
    passes(&begin(days(1), steps));
}

#[test]
fn restarts_on_a_date_set_forward_or_wrong_at_boot() {
    let steps = vec![
        hours(1),
        Step::Download,
        step_clock(10 * DAY),
        off(HOUR, Boot::Kept),
        hours(2),
        off(HOUR, Boot::FlatBattery),
        minutes(5),
        correct(),
        hours(2),
    ];
    passes(&Sequence {
        seen_lag: None,
        ..begin(days(3), steps)
    });
}

#[test]
fn a_first_start_on_a_wrong_date_held() {
    for start_error in [-30 * DAY, 30 * DAY] {
        let steps = vec![
            hours(2),
            Step::Download,
            correct(),
            hours(3),
            Step::Download,
            hours(2),
        ];
        passes(&Sequence {
            seen_lag: None,
            start_error,
            stored: vec![DAY, 5 * DAY],
            ..begin(days(2), steps)
        });
    }
}

#[test]
fn downloads_on_a_wrong_clock_kept_once_it_is_right() {
    for policy in [days(1), Retention::Items(2)] {
        let steps = vec![
            hours(1),
            step_clock(-START_OF_1970),
            hours(2),
            Step::Download,
            correct(),
            hours(2),
            off(DAY, Boot::FlatBattery),
            hours(2),
            Step::Download,
            correct(),
            hours(2),
            step_clock(3 * DAY),
            hours(2),
            Step::Download,
            correct(),
            hours(3),
        ];
        passes(&begin(policy, steps));
    }
}

/// The wall time a clock that reads 1970 is off by.
const START_OF_1970: i64 = crate::support::history::START;

#[test]
fn slow_clocks_and_late_downloads() {
    let steps = vec![
        Step::Clock(Set::Gain(-110)),
        hours(3),
        Step::Download,
        hours(1),
        correct(),
        minutes(50),
        off(DAY, Boot::Kept),
        minutes(5),
        Step::Download,
        hours(3),
        Step::RemoveAndUndo(0),
        hours(30),
    ];
    passes(&begin(days(1), steps));
}

/// The bar alone would excuse this download; the `history.highest` floor must
/// not.
#[test]
fn a_clock_behind_then_set_right_never_makes_its_downloads_look_old() {
    let removals = passes(&begin(
        days(1),
        vec![
            hours(2),
            Step::Download,
            step_clock(-3 * DAY),
            hours(2),
            Step::Download,
            correct(),
            hours(26),
        ],
    ));
    let download = removal(&removals, 2).expect("the download made behind is removed");
    let after = download.at - download.origin;
    assert!(
        after >= DAY,
        "the download made behind went {after}s after it completed"
    );
}

#[test]
fn a_clock_behind_held_stamps_no_download_before_the_highest_time_believed() {
    let sequence = begin(
        days(1),
        vec![
            hours(2),
            Step::Download,
            step_clock(-3 * DAY),
            hours(2),
            Step::Download,
            hours(2),
        ],
    );
    let stamps = stamps(&sequence);
    assert!(
        stamps.iter().any(|stamp| stamp.place == 1),
        "the download on the right clock ages: {stamps:?}"
    );
    let early: Vec<&Floored> = stamps.iter().filter(|stamp| stamp.is_early()).collect();
    assert!(
        early.is_empty(),
        "ageing starts before the highest time believed: {early:?}"
    );
}

#[test]
fn a_clock_behind_after_a_short_first_run_stamps_nothing_before_the_highest_time() {
    let sequence = begin(
        days(1),
        vec![
            minutes(40),
            off(0, Boot::Kept),
            minutes(91),
            step_clock(-156 * MINUTE),
            minutes(75),
            Step::Download,
            minutes(30),
        ],
    );
    let stamps = stamps(&sequence);
    let early: Vec<&Floored> = stamps.iter().filter(|stamp| stamp.is_early()).collect();
    assert!(
        early.is_empty(),
        "ageing starts before the highest time believed: {early:?}"
    );
}
