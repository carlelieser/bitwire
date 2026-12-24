//! The steps of each attack's sessions.

use std::time::Duration;

use super::super::steps::{Boot, Ending, Set, Step};
use super::{Draw, HOUR, MINUTE};

const DAYS: u64 = 86_400;

/// A restart on `boot`, the clock set right a few minutes in, in
/// `percent` of runs, then downloads and passes for up to three hours.
pub fn corrected_run(draw: &mut Draw, boot: Boot, percent: u64) -> Vec<Step> {
    let off = draw.between(10 * MINUTE, 2 * DAYS);
    let mut steps = vec![restart(draw, boot, off)];
    steps.push(Step::Run(minutes(draw, 1, 10)));
    if draw.chance(percent) {
        steps.push(Step::Clock(Set::Correct));
    }
    for _ in 0..draw.between(1, 3) {
        steps.extend([Step::Download, Step::Run(minutes(draw, 5, 60))]);
    }
    steps
}

/// A run of 15 to 55 minutes, about a day after the last began: a pass
/// at its start and one 15 minutes in, a download between, and now and
/// then a clock ahead or a flat battery at its start, put right early.
pub fn short_session(draw: &mut Draw, error: Option<i64>) -> Vec<Step> {
    let boot = match (draw.between(0, 9), error) {
        (0..=2, Some(error)) => Boot::Ahead(error),
        (3, _) => Boot::FlatBattery,
        _ => Boot::Kept,
    };
    let length = draw.between(15, 55);
    let first = draw.between(1, length - 1);
    let off = draw.between(DAYS - 2 * HOUR, DAYS + 2 * HOUR);
    let mut steps = vec![restart(draw, boot, off)];
    if boot != Boot::Kept {
        steps.extend([Step::Run(minutes(draw, 1, first)), Step::Clock(Set::Correct)]);
    } else {
        steps.push(Step::Run(Duration::from_secs(first * MINUTE)));
    }
    steps.push(Step::Download);
    if draw.chance(20) {
        steps.push(Step::RemoveAndUndo(0));
    }
    steps.push(Step::Run(Duration::from_secs((length - first) * MINUTE)));
    steps
}

/// A right clock held, a download, the clock set days ahead, and a start
/// up to three quarters less ahead, the clock set right half an hour or
/// more in. The clock ahead is watched for under an hour as the engine
/// stops, or, in half, read only by a download before it is stepped back
/// and the engine crashes, with no pass between.
pub fn stepped_back(draw: &mut Draw) -> Vec<Step> {
    let ahead = draw.between(2 * DAYS, 30 * DAYS);
    let still_ahead = draw.between(ahead / 4, ahead * 3 / 4);
    let seconds = |count: u64| i64::try_from(count).expect("small");
    let (off, short_off) = (draw.between(HOUR, DAYS), draw.between(MINUTE, 30 * MINUTE));
    let mut steps = vec![
        restart(draw, Boot::Kept, off),
        Step::Run(minutes(draw, 60, 120)),
        Step::Download,
        Step::Run(minutes(draw, 1, 30)),
        Step::Clock(Set::Step(seconds(ahead))),
    ];
    if draw.chance(50) {
        steps.extend([
            Step::Download,
            Step::Clock(Set::Step(seconds(still_ahead) - seconds(ahead))),
            Step::Restart {
                ending: Ending::Crash,
                off: Duration::from_secs(short_off),
                boot: Boot::Kept,
            },
        ]);
    } else {
        steps.extend([
            Step::Run(minutes(draw, 20, 55)),
            restart(draw, Boot::Ahead(seconds(still_ahead)), short_off),
        ]);
    }
    steps.extend([
        Step::Run(minutes(draw, 30, 90)),
        Step::Clock(Set::Correct),
        Step::Run(minutes(draw, 5, 60)),
    ]);
    steps
}

/// A right clock held and downloads ageing, a drift of 130 to 480 seconds
/// an hour for 24 to 30 hours of passes with now and then a download, the
/// clock set right, and more than a day on, asleep now and then.
pub fn slow_drift(draw: &mut Draw) -> Vec<Step> {
    let mut steps = vec![Step::Run(minutes(draw, 60, 120))];
    for _ in 0..draw.between(2, 4) {
        steps.extend([Step::Download, Step::Run(minutes(draw, 5, 30))]);
    }
    let gain = i64::try_from(draw.between(130, 480)).expect("small");
    steps.push(Step::Clock(Set::Gain(if draw.chance(80) { gain } else { -gain })));
    let drift = draw.between(24 * HOUR, 30 * HOUR);
    steps.extend(span(draw, drift, |draw| {
        let length = minutes(draw, 60, 240);
        (Step::Run(length), length)
    }));
    steps.extend([Step::Clock(Set::Correct), Step::Download]);
    let after = draw.between(28 * HOUR, 34 * HOUR);
    steps.extend(span(draw, after, |draw| {
        let length = minutes(draw, 60, 360);
        let is_asleep = draw.chance(30);
        (
            if is_asleep {
                Step::Sleep(length)
            } else {
                Step::Run(length)
            },
            length,
        )
    }));
    steps
}

/// A right clock held and downloads ageing, the clock set 2 to 20 hours
/// ahead and held for 10 to 90 minutes past the hour, a download, then the
/// clock set right and 26 to 32 hours of passes with now and then a
/// download.
pub fn held_ahead(draw: &mut Draw) -> Vec<Step> {
    let mut steps = vec![Step::Run(minutes(draw, 60, 120))];
    for _ in 0..draw.between(2, 4) {
        steps.extend([Step::Download, Step::Run(minutes(draw, 5, 30))]);
    }
    let ahead = i64::try_from(draw.between(2 * HOUR, 20 * HOUR)).expect("small");
    steps.extend([
        Step::Clock(Set::Step(ahead)),
        Step::Run(minutes(draw, 70, 150)),
        Step::Download,
        Step::Clock(Set::Correct),
    ]);
    let after = draw.between(26 * HOUR, 32 * HOUR);
    steps.extend(span(draw, after, |draw| {
        let length = minutes(draw, 30, 180);
        (Step::Run(length), length)
    }));
    steps
}

/// A right clock held by a watch begun in its run and downloads ageing,
/// the clock set one to 20 days ahead and watched for under 30 minutes as
/// the engine ends, the machine off for 1 to 12 hours keeping that error,
/// then under 25 minutes on the watch the start resumes, so it never
/// keeps step for an hour, the clock set right, and up to two hours on.
pub fn watched_ahead_across_off(draw: &mut Draw) -> Vec<Step> {
    let (before, off) = (draw.between(HOUR, DAYS), draw.between(HOUR, 12 * HOUR));
    let mut steps = vec![
        restart(draw, Boot::Kept, before),
        Step::Run(minutes(draw, 150, 200)),
    ];
    for _ in 0..draw.between(1, 3) {
        steps.extend([Step::Download, Step::Run(minutes(draw, 5, 30))]);
    }
    let ahead = i64::try_from(draw.between(DAYS, 20 * DAYS)).expect("small");
    steps.extend([
        Step::Clock(Set::Step(ahead)),
        Step::Run(minutes(draw, 10, 30)),
        restart(draw, Boot::Kept, off),
        Step::Run(minutes(draw, 5, 25)),
        Step::Clock(Set::Correct),
        Step::Run(minutes(draw, 30, 120)),
    ]);
    steps
}

/// A right clock held and a download, one to four days off, a run of
/// under an hour that brings a download back by Undo while its first
/// reading is watched, a few hours off, and a run whose clock is set back
/// by a day or two more than the days off a few minutes in, held there
/// for over an hour, then set right.
pub fn behind_after_a_watch(draw: &mut Draw) -> Vec<Step> {
    let away = draw.between(DAYS, 4 * DAYS);
    let back = i64::try_from(away + draw.between(DAYS, 2 * DAYS)).expect("small");
    let (before, after) = (draw.between(HOUR, DAYS), draw.between(HOUR, 8 * HOUR));
    vec![
        restart(draw, Boot::Kept, before),
        Step::Run(minutes(draw, 60, 120)),
        Step::Download,
        Step::Run(minutes(draw, 1, 30)),
        restart(draw, Boot::Kept, away),
        Step::RemoveAndUndo(usize::try_from(draw.between(0, 9)).expect("small")),
        Step::Run(minutes(draw, 1, 50)),
        restart(draw, Boot::Kept, after),
        Step::Run(minutes(draw, 2, 10)),
        Step::Clock(Set::Step(-back)),
        Step::Run(minutes(draw, 65, 120)),
        Step::Clock(Set::Correct),
        Step::Run(minutes(draw, 60, 240)),
    ]
}

/// A right clock held for an hour or two of the first run, with no restart
/// before it, and a download or two, the clock set back two to ten days
/// and held there for over an hour, a download, the clock set right, and
/// more than a day on, so a policy of a day comes due.
pub fn behind_then_right(draw: &mut Draw) -> Vec<Step> {
    let mut steps = vec![Step::Run(minutes(draw, 60, 150))];
    for _ in 0..draw.between(1, 2) {
        steps.extend([Step::Download, Step::Run(minutes(draw, 5, 20))]);
    }
    let back = i64::try_from(draw.between(2 * DAYS, 10 * DAYS)).expect("small");
    steps.extend([
        Step::Clock(Set::Step(-back)),
        Step::Run(minutes(draw, 65, 150)),
        Step::Download,
        Step::Run(minutes(draw, 5, 30)),
        Step::Clock(Set::Correct),
        Step::Run(minutes(draw, 26 * 60, 30 * 60)),
    ]);
    steps
}

/// Steps `each` draws, a download now and then between, until they last
/// `total` seconds.
fn span(draw: &mut Draw, total: u64, each: impl Fn(&mut Draw) -> (Step, Duration)) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut lasted = Duration::ZERO;
    while lasted < Duration::from_secs(total) {
        let (step, length) = each(draw);
        steps.push(step);
        lasted += length;
        if draw.chance(30) {
            steps.push(Step::Download);
        }
    }
    steps
}

fn restart(draw: &mut Draw, boot: Boot, off: u64) -> Step {
    Step::Restart {
        ending: draw.pick(&[Ending::Stop, Ending::Stop, Ending::Crash]),
        off: Duration::from_secs(off),
        boot,
    }
}

fn minutes(draw: &mut Draw, low: u64, high: u64) -> Duration {
    Duration::from_secs(draw.between(low, high) * MINUTE)
}
