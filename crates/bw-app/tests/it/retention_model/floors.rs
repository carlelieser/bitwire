//! What each block of 50 seeds must reach, as `check_seeds` asserts.

use super::coverage::Coverage;

/// What each block of 50 seeds reaches on this engine, exactly: the
/// counts are deterministic, so these are lower bounds with no margin.
/// Each keeps a path reached, in order: removals under days, where an
/// early one shows; removals after a correction, B3's delay; holds that
/// write ageing starts late; passes, which the items and schedule checks
/// need; seeds on each side of the bar's exception; starts behind a
/// reading an act took, B2's crash; removals as the clock drifts, M5's
/// path; removals once the clock is right again after a wrong one, the
/// lateness bound's; and removals once a clock held ahead reads right,
/// M9's.
pub const FLOORS: [Coverage; 10] = [
    floor([291, 47, 368, 1029, 14, 28, 19, 25, 180, 36]),
    floor([277, 45, 331, 959, 18, 21, 24, 17, 144, 24]),
    floor([300, 35, 379, 1053, 13, 24, 8, 27, 159, 51]),
    floor([271, 64, 301, 967, 18, 21, 10, 54, 121, 22]),
    floor([291, 59, 402, 1006, 18, 23, 9, 23, 176, 55]),
    floor([287, 81, 392, 1016, 18, 28, 9, 41, 168, 15]),
    floor([208, 27, 402, 1030, 9, 31, 18, 3, 112, 7]),
    floor([337, 76, 425, 990, 21, 21, 7, 37, 185, 30]),
    floor([273, 42, 378, 1006, 19, 23, 15, 34, 151, 29]),
    floor([238, 47, 388, 992, 25, 17, 10, 19, 101, 30]),
];

/// A floor from its counts, in the order of [`Coverage`]'s fields.
const fn floor(counts: [u64; 10]) -> Coverage {
    let [
        removals,
        after_correction,
        held,
        passes,
        excepted,
        unexcepted,
        behind_unstored,
        drifting,
        settled,
        set_right,
    ] = counts;
    Coverage {
        removals,
        after_correction,
        held,
        passes,
        excepted,
        unexcepted,
        behind_unstored,
        drifting,
        settled,
        set_right,
    }
}
