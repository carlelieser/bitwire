//! Sequences of one shape each, which the mixed draw all but never makes:
//! a clock ahead at every start and set right early in each run, a
//! firmware date at every start, days of short sessions with completions
//! and passes in every one, a clock stepped back while off to a time still
//! ahead, behind the watch the last run stored or the reading a download
//! took, a clock that gains a little more than the slack an hour for a
//! day, then is set right, and a clock held hours ahead, then set right
//! for more than a day.

use bw_core::retention::Retention;

use super::super::steps::{Boot, Sequence, Step};
use super::shapes::{corrected_run, held_ahead, short_session, slow_drift, stepped_back};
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
