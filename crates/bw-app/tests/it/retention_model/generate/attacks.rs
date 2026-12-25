use bw_core::retention::Retention;

use super::super::steps::{Boot, Sequence, Step};
use super::shapes::{
    behind_after_a_watch, behind_then_right, corrected_run, held_ahead, short_session, slow_drift,
    stepped_back, watched_ahead_across_off,
};
use super::{DAY, Draw, HOUR, MINUTE};

const DAYS: u64 = 86_400;

/// Mixed into the seed for the attack's draw, so it leaves the steps of a mixed
/// sequence unchanged.
pub const STREAM: u64 = 0xA77A_C4ED_5EED_0001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attack {
    AheadAtEveryStart,
    FirmwareAtEveryStart,
    ShortSessions,
    SteppedBackWhileOff,
    SlowDrift,
    HeldAheadThenRight,
    WatchedAheadAcrossOff,
    BehindAfterAWatch,
    BehindThenRight,
}

/// Assigned, so each block of 50 seeds reaches each of these paths twice
/// whatever the draw.
const ASSIGNED: [(u64, Attack); 3] = [
    (5, Attack::BehindThenRight),
    (11, Attack::WatchedAheadAcrossOff),
    (23, Attack::BehindAfterAWatch),
];

impl Attack {
    pub fn assigned(seed: u64) -> Option<Self> {
        ASSIGNED
            .iter()
            .find(|(residue, _)| seed % 25 == *residue)
            .map(|(_, attack)| *attack)
    }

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
            _ if self.is_by_days() => Retention::Days(1),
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

    fn error(self, draw: &mut Draw) -> Option<i64> {
        let is_ahead = match self {
            Self::AheadAtEveryStart => true,
            Self::FirmwareAtEveryStart | Self::SteppedBackWhileOff => false,
            Self::SlowDrift | Self::HeldAheadThenRight => false,
            Self::WatchedAheadAcrossOff | Self::BehindAfterAWatch => false,
            Self::BehindThenRight => false,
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
            Self::WatchedAheadAcrossOff => watched_ahead_across_off(draw),
            Self::BehindAfterAWatch => behind_after_a_watch(draw),
            Self::BehindThenRight => behind_then_right(draw),
        }
    }

    fn is_by_days(self) -> bool {
        let is_long_run = matches!(self, Self::SlowDrift | Self::HeldAheadThenRight);
        let is_watched = matches!(self, Self::WatchedAheadAcrossOff | Self::BehindAfterAWatch);
        is_long_run || is_watched || self == Self::BehindThenRight
    }
}
