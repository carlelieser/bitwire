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
