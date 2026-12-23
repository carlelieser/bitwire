//! Readings a person's act took, and starts behind them.

use super::*;

/// A download reads the clock 21 days ahead and stores nothing else; the
/// clock goes back to 14 days ahead and the engine crashes. That start is
/// behind the reading the download took, so it is never believed in its
/// run, and the download that aged on a right clock is kept.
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
