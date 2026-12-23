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
    floor([301, 47, 340, 1026, 15, 27, 16, 25, 191, 36, 30, 153]),
    floor([270, 41, 308, 976, 19, 20, 17, 17, 142, 19, 17, 918]),
    floor([290, 27, 360, 1057, 15, 23, 8, 19, 171, 51, 31, 43]),
    floor([279, 60, 285, 965, 17, 23, 10, 54, 131, 13, 32, 468]),
    floor([293, 53, 380, 1014, 19, 23, 9, 23, 188, 49, 28, 296]),
    floor([292, 73, 375, 1024, 19, 27, 8, 34, 179, 15, 21, 296]),
    floor([223, 27, 379, 1023, 10, 30, 18, 3, 131, 7, 22, 64]),
    floor([334, 76, 397, 978, 21, 21, 6, 37, 191, 30, 28, 621]),
    floor([269, 38, 363, 1010, 18, 24, 14, 20, 163, 29, 42, 35]),
    floor([249, 43, 360, 995, 26, 16, 10, 19, 112, 30, 43, 420]),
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
