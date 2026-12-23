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
        vec![
            hours(1),
            Step::Download,
            Step::Clock(Set::Gain(400)),
            hours(26),
        ],
    ));
}
