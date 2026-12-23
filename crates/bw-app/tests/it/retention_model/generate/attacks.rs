//! Sequences of one shape each, which the mixed draw all but never makes:
//! a clock ahead at every start and set right early in each run, a
//! firmware date at every start, days of short sessions with completions
//! and passes in every one, a clock stepped back while off to a time still
//! ahead, behind the watch the last run stored or the reading a download
//! took, a clock that gains a little more than the slack an hour for a
//! day, then is set right, and a clock held hours ahead, then set right
//! for more than a day.

use std::time::Duration;

use bw_core::retention::Retention;

use super::super::steps::{Boot, Ending, Sequence, Set, Step};
use super::{DAY, Draw, HOUR, MINUTE};

const DAYS: u64 = 86_400;

/// Mixed into the seed for the draw of the attack, so the steps of a
/// mixed sequence are drawn as they were before attacks were added.
pub const STREAM: u64 = 0xA77A_C4ED_5EED_0001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attack {
    /// The wall clock reads ahead at every start, mostly by the same
    /// error, now and then by half or twice it, and the network sets it
    /// right a few minutes into nine runs in ten.
    AheadAtEveryStart,
    /// A flat battery: every start reads 2001, and the network mostly
    /// sets it right a few minutes in.
    FirmwareAtEveryStart,
    /// Runs of under an hour, a day or so apart, a download and a pass in
    /// every one; the clock mostly right.
    ShortSessions,
    /// Runs on a right clock that is then set days ahead and watched for
    /// under an hour as the engine stops, or read only by a download just
    /// before a crash; the next start reads less far ahead, behind it,
    /// until the network sets it right.
    SteppedBackWhileOff,
    /// A right clock held, downloads ageing, then a wall clock that gains
    /// (now and then loses) 130 to 480 seconds an hour for a day or more,
    /// so the downloads come due while it drifts, then set right and run
    /// on for more than a day.
    SlowDrift,
    /// A right clock held, downloads ageing, then the wall clock set 2 to
    /// 20 hours ahead and held, a download, and the clock set right and
    /// run on for more than a day, so the downloads come due on it.
    HeldAheadThenRight,
}

impl Attack {
    /// The attack a seed's own draw picks, for 64 in 100 seeds; `None` for
    /// a mixed sequence.
    pub fn drawn(draw: &mut Draw) -> Option<Self> {
        match draw.between(0, 99) {
            0..=13 => Some(Self::AheadAtEveryStart),
            14..=27 => Some(Self::FirmwareAtEveryStart),
            28..=41 => Some(Self::ShortSessions),
            42..=49 => Some(Self::SteppedBackWhileOff),
            50..=57 => Some(Self::SlowDrift),
            58..=63 => Some(Self::HeldAheadThenRight),
            _ => None,
        }
    }

    pub fn sequence(self, draw: &mut Draw, length: usize) -> Sequence {
        let error = self.error(draw);
        let policy = match draw.between(0, 9) {
            _ if self.is_long_run() => Retention::Days(1),
            0..=5 => Retention::Days(1),
            6 | 7 => Retention::Days(2),
            _ => Retention::Items(u32::try_from(draw.between(1, 3)).expect("small")),
        };
        let mut steps = Vec::new();
        while steps.len() < length {
            steps.extend(self.session(draw, error));
        }
        steps.truncate(length);
        Sequence {
            seen_lag: Some(draw.pick(&[0, DAY])),
            start_error: error.filter(|_| self == Self::AheadAtEveryStart).unwrap_or(0),
            stored: Vec::new(),
            policy,
            steps,
        }
    }

    /// How far ahead the clock reads at a start: from minutes to weeks for
    /// the clock ahead, and, in a third of short sessions, for those too.
    fn error(self, draw: &mut Draw) -> Option<i64> {
        let is_ahead = match self {
            Self::AheadAtEveryStart => true,
            Self::FirmwareAtEveryStart | Self::SteppedBackWhileOff => false,
            Self::SlowDrift | Self::HeldAheadThenRight => false,
            Self::ShortSessions => draw.chance(33),
        };
        let seconds = match draw.between(0, 2) {
            0 => draw.between(3 * MINUTE, 2 * HOUR),
            1 => draw.between(2 * HOUR, 2 * DAYS),
            _ => draw.between(2 * DAYS, 30 * DAYS),
        };
        is_ahead.then(|| i64::try_from(seconds).expect("small"))
    }

    fn session(self, draw: &mut Draw, error: Option<i64>) -> Vec<Step> {
        match self {
            Self::AheadAtEveryStart => {
                let error = error.expect("an error");
                let ahead = match draw.between(0, 3) {
                    0 => error / 2,
                    1 => error * 2,
                    _ => error,
                };
                corrected_run(draw, Boot::Ahead(ahead), 90)
            }
            Self::FirmwareAtEveryStart => corrected_run(draw, Boot::FlatBattery, 80),
            Self::ShortSessions => short_session(draw, error),
            Self::SteppedBackWhileOff => stepped_back(draw),
            Self::SlowDrift => slow_drift(draw),
            Self::HeldAheadThenRight => held_ahead(draw),
        }
    }

    /// Runs of more than a day, so a policy of a day comes due in one.
    fn is_long_run(self) -> bool {
        matches!(self, Self::SlowDrift | Self::HeldAheadThenRight)
    }
}

/// A restart on `boot`, the clock set right a few minutes in, in
/// `percent` of runs, then downloads and passes for up to three hours.
fn corrected_run(draw: &mut Draw, boot: Boot, percent: u64) -> Vec<Step> {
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
fn short_session(draw: &mut Draw, error: Option<i64>) -> Vec<Step> {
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
fn stepped_back(draw: &mut Draw) -> Vec<Step> {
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
fn slow_drift(draw: &mut Draw) -> Vec<Step> {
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
fn held_ahead(draw: &mut Draw) -> Vec<Step> {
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
