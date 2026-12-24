//! The paths review found to the bar, each as the sequence that took it.

use super::*;

/// W1: a start that reads a flat battery's date, far behind the last run,
/// is held after an hour; a download two hours in must not age from the
/// highest time believed, nineteen days before it finished, once the
/// network sets the clock right ten minutes later.
#[test]
fn w1_a_start_behind_the_last_ages_no_download_from_before_it() {
    passes(&begin(
        days(7),
        vec![
            hours(1),
            off(19 * DAY, Boot::FlatBattery),
            hours(2),
            Step::Download,
            minutes(10),
            correct(),
            hours(2),
        ],
    ));
}

/// W2: a wall clock gaining 100 seconds every 15 minutes is in step at
/// each pass, and never keeps step for an hour; the time the history ages
/// by must not creep ahead with it.
#[test]
fn w2_a_clock_gaining_in_small_steps_does_not_take_the_trusted_time_ahead() {
    passes(&begin(
        days(1),
        vec![hours(1), Step::Download, Step::Clock(Set::Gain(400)), hours(26)],
    ));
}

/// W3: a start reads ten days ahead and is watched; 59 minutes in the
/// clock is stepped back to five days ahead. The time watched on the first
/// reading must not count for the second.
#[test]
fn w3_a_step_back_restarts_the_time_watched() {
    passes(&begin(
        days(1),
        vec![
            hours(1),
            Step::Download,
            step_clock(10 * DAY),
            off(MINUTE, Boot::Kept),
            minutes(59),
            step_clock(-5 * DAY),
            minutes(5),
        ],
    ));
}

/// W4: a watch resumed after a day off is held ten minutes into the next
/// run, believing a time a day behind the clock. A clock set back to that
/// time is in step with it, but no hold kept step with it: a download then
/// must not age from it.
#[test]
fn w4_a_hold_the_clock_is_not_in_step_with_lets_no_download_age_at_once() {
    passes(&begin(
        days(1),
        vec![
            minutes(50),
            off(DAY, Boot::Kept),
            minutes(10),
            step_clock(-DAY),
            minutes(2),
            Step::Download,
            minutes(5),
            correct(),
            minutes(70),
        ],
    ));
}

/// As W4, the clock standing still while off: it reads in step with the
/// resumed watch's belief, a day behind, as the watch is held.
#[test]
fn a_hold_on_a_clock_that_stood_still_lets_no_download_age_at_once() {
    passes(&begin(
        days(1),
        vec![
            minutes(50),
            off(DAY, Boot::StoodStill),
            minutes(10),
            Step::Download,
            minutes(5),
            correct(),
            minutes(70),
        ],
    ));
}

/// Found by the model (seed 359): a job Undo brings back three days into
/// a run that is still watching its first reading is placed after it, and
/// the run ends before the hour. The next start reads a flat battery's
/// date and is held behind the highest time believed, which is the last
/// run's start, three days before the Undo: that hold must not start the
/// job ageing there.
#[test]
fn a_hold_behind_the_highest_time_owes_no_job_of_a_run_that_watched() {
    passes(&begin(
        days(2),
        vec![
            Step::Download,
            hours(1),
            off(3 * DAY, Boot::Kept),
            Step::RemoveAndUndo(0),
            off(4 * HOUR, Boot::FlatBattery),
            minutes(66),
            correct(),
            hours(2),
        ],
    ));
}

/// The lateness W3's fix allows: a clock two hours ahead at every start,
/// stepped back a minute into each 30-minute run, is never held, and the
/// history ages by the lower bound alone.
#[test]
fn a_clock_ahead_at_every_start_and_set_right_early_is_late_never_early() {
    let mut steps = vec![step_clock(2 * HOUR)];
    for _ in 0..4 {
        steps.extend([
            off(DAY - 30 * MINUTE, Boot::Kept),
            minutes(1),
            correct(),
            minutes(28),
            Step::Download,
            minutes(1),
            step_clock(2 * HOUR),
        ]);
    }
    passes(&begin(days(1), steps));
}

/// A clock three days ahead or behind kept step for hours and was put
/// right before the download: its error is no allowance for that
/// download, so an engine believing the later two-day jump at once
/// removes it a day early.
#[test]
fn a_clock_put_right_before_a_download_allows_it_nothing() {
    for wrong in [3 * DAY, -3 * DAY] {
        passes(&begin(
            days(1),
            vec![
                hours(2),
                step_clock(wrong),
                hours(2),
                correct(),
                hours(2),
                Step::Download,
                step_clock(2 * DAY),
                minutes(16),
            ],
        ));
    }
}

/// Seed 359's path once a start behind the last earns nothing: the job
/// Undo brings back three days into a run that ends while watching is left
/// unstamped. The next run's clock is set five days back as it starts,
/// behind the time trusted, which lags by the time off; it is followed
/// down and held an hour later, behind the highest time believed, three
/// days before the Undo. Owing the job there, as before 87119367, stamps
/// it with that highest time, which no clock read while it was listed, and
/// removes it a day early once the clock is set right. It ages as a job
/// that completes at the Undo does, so it goes no sooner than its days
/// after the Undo.
#[test]
fn a_hold_behind_the_highest_time_a_run_later_owes_no_job_of_a_run_that_watched() {
    let removals = passes(&begin(
        days(2),
        vec![
            Step::Download,
            hours(1),
            off(3 * DAY, Boot::Kept),
            Step::RemoveAndUndo(0),
            off(4 * HOUR, Boot::Kept),
            minutes(5),
            step_clock(-5 * DAY),
            minutes(70),
            correct(),
            hours(2),
        ],
    ));
    if let Some(undone) = removal(&removals, 2) {
        let after_undo = undone.at - undone.origin;
        assert!(
            after_undo >= 2 * DAY,
            "the job back by Undo went {after_undo}s after the Undo"
        );
    }
}

/// A flat battery's date at a start behind a run whose clock was a day
/// ahead is never excused, whatever the run before read.
#[test]
fn a_firmware_date_after_a_wrong_clock_allows_nothing() {
    passes(&begin(
        days(1),
        vec![
            step_clock(DAY),
            off(MINUTE, Boot::FlatBattery),
            hours(2),
            Step::Download,
            correct(),
            minutes(16),
        ],
    ));
}

/// A clock ten days ahead is watched from the pass after it was set, 35
/// minutes as the engine stops; the next start reads five days ahead,
/// behind the watch: the time watched must not count for that reading.
#[test]
fn a_start_behind_a_stored_watch_keeps_none_of_its_time() {
    passes(&begin(
        days(1),
        vec![
            hours(2),
            Step::Download,
            step_clock(10 * DAY),
            minutes(50),
            off(MINUTE, Boot::Ahead(5 * DAY)),
            minutes(30),
        ],
    ));
}

/// Found by the model (seed 31): a download ages on a right clock, the
/// clock is set 21 days ahead and watched as the engine stops, and the
/// next start reads 14 days ahead, behind that watch. A clock whose error
/// began at a start behind the last reading is not excused in that run,
/// so the download must not go by it.
#[test]
fn a_clock_from_a_start_behind_the_last_is_never_excused_in_its_run() {
    passes(&Sequence {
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
            ],
        )
    });
}
