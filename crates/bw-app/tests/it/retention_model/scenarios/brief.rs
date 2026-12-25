use super::*;

#[test]
fn a_start_behind_the_last_ages_no_download_from_before_it() {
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

#[test]
fn a_clock_gaining_in_small_steps_does_not_take_the_trusted_time_ahead() {
    passes(&begin(
        days(1),
        vec![hours(1), Step::Download, Step::Clock(Set::Gain(400)), hours(26)],
    ));
}

#[test]
fn a_step_back_restarts_the_time_watched() {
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

#[test]
fn a_hold_the_clock_is_not_in_step_with_lets_no_download_age_at_once() {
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
