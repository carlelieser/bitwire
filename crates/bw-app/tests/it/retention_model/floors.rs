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
/// lateness bound's; removals once a clock held ahead reads right, M9's;
/// starts that go on with a watch ahead short of an hour, M3's; and jobs
/// listed from an earlier run and not yet ageing as a clock behind is
/// held, M6's.
pub const FLOORS: [Coverage; 10] = [
    floor([314, 47, 332, 1002, 16, 26, 16, 25, 207, 36, 27, 153]),
    floor([293, 41, 311, 960, 20, 19, 15, 17, 168, 19, 16, 748]),
    floor([299, 27, 355, 1044, 17, 22, 8, 19, 194, 51, 30, 43]),
    floor([289, 60, 268, 964, 17, 23, 10, 43, 157, 13, 30, 465]),
    floor([313, 46, 375, 1003, 21, 21, 6, 23, 208, 49, 28, 296]),
    floor([297, 68, 357, 1004, 20, 26, 8, 34, 197, 15, 20, 296]),
    floor([239, 27, 372, 1012, 12, 28, 14, 3, 150, 7, 21, 64]),
    floor([357, 76, 388, 970, 22, 21, 6, 37, 221, 30, 27, 618]),
    floor([289, 38, 367, 1003, 20, 22, 12, 15, 189, 29, 37, 35]),
    floor([273, 43, 358, 974, 28, 14, 10, 19, 136, 30, 43, 420]),
];

/// A floor from its counts, in the order of [`Coverage`]'s fields.
const fn floor(counts: [u64; 12]) -> Coverage {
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
        resumed_short,
        held_behind,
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
        resumed_short,
        held_behind,
    }
}
