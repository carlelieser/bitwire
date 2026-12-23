//! What the engine keeps of its belief about the wall clock between runs.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use crate::ports::Ageing;
use crate::time::Timestamp;

/// The belief as a run leaves it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    /// The trusted time as of the last pass; `None` before any was.
    pub seen: Option<Timestamp>,
    /// The highest trusted time ever believed.
    pub highest: StoredHighest,
    /// A reading ahead of it still watched.
    pub pending: Option<StoredPending>,
    /// The ageing starts a hold owes that are not all written yet.
    pub ageing: Option<Ageing>,
    /// The last wall clock reading the engine took and acted on: the next
    /// start is behind it when it reads earlier beyond the slack.
    pub read: LastRead,
}

/// The last wall clock reading the engine took and acted on, as a start
/// finds it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LastRead {
    /// None is stored, as before a first start.
    #[default]
    Absent,
    At(Timestamp),
    /// One is stored that cannot be read: the start is taken as behind it,
    /// as reading none would lower the floor the start is checked against.
    Unreadable,
}

impl LastRead {
    /// The reading, when one is stored and readable.
    pub fn time(self) -> Option<Timestamp> {
        match self {
            Self::At(time) => Some(time),
            Self::Absent | Self::Unreadable => None,
        }
    }
}

/// The highest trusted time ever believed, as a start finds it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoredHighest {
    /// None is stored, as before a first pass.
    #[default]
    Absent,
    At(Timestamp),
    /// One is stored that cannot be read: it is rebuilt, as reading none
    /// would lower the floor no job ages from before.
    Unreadable,
}

impl StoredHighest {
    /// The time, when one is stored and readable.
    pub fn time(self) -> Option<Timestamp> {
        match self {
            Self::At(time) => Some(time),
            Self::Absent | Self::Unreadable => None,
        }
    }
}

impl Stored {
    /// What an unreadable `highest` is rebuilt as: the latest of the
    /// believed times the store still holds, `seen`, the time `ageing`
    /// holds, and `latest_ageing_start`, the latest a complete job ages
    /// from. No raw reading is among them: none was believed.
    pub fn rebuilt_highest(&self, latest_ageing_start: Option<Timestamp>) -> Option<Timestamp> {
        let ageing = self.ageing.map(|ageing| ageing.at);
        [self.seen, ageing, latest_ageing_start]
            .into_iter()
            .flatten()
            .max()
    }

    /// The floor no job ages from before, as the last run left it.
    pub(super) fn highest_floor(&self) -> Option<Timestamp> {
        match self.highest {
            StoredHighest::Absent => self.seen,
            StoredHighest::At(highest) => self.seen.max(Some(highest)),
            StoredHighest::Unreadable => self.rebuilt_highest(None),
        }
    }
}

/// A watched reading, as a run leaves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredPending {
    /// The wall clock reading first watched.
    pub first: Timestamp,
    /// The wall time it is next expected at: the next start's wall clock
    /// may not be behind it.
    pub expected: Timestamp,
    /// The running time it was watched for so far.
    pub watched: Duration,
    /// The last place in the completion order handed out as it was first
    /// read: only the jobs placed up to it start to age once it is believed.
    pub completions: u64,
}

/// The text of a mark is not the whole numbers it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAMark;

/// Four numbers: the first reading and the expected time, in Unix
/// seconds, the seconds watched, and the place in the completion order.
impl fmt::Display for StoredPending {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (first, expected) = (self.first.0, self.expected.0);
        let (watched, completions) = (self.watched.as_secs(), self.completions);
        write!(formatter, "{first} {expected} {watched} {completions}")
    }
}

impl FromStr for StoredPending {
    type Err = NotAMark;

    fn from_str(text: &str) -> Result<Self, NotAMark> {
        let [first, expected, watched, completions] = numbers(text)?;
        let as_count = |number: i64| u64::try_from(number).map_err(|_| NotAMark);
        Ok(Self {
            first: Timestamp(first),
            expected: Timestamp(expected),
            watched: Duration::from_secs(as_count(watched)?),
            completions: as_count(completions)?,
        })
    }
}

/// Two numbers: the time to start ageing at, in Unix seconds, and the
/// last place in the completion order it starts.
impl fmt::Display for StoredAgeing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.0.at.0, self.0.through)
    }
}

/// [`Ageing`] as the engine marks keep it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredAgeing(pub Ageing);

impl FromStr for StoredAgeing {
    type Err = NotAMark;

    fn from_str(text: &str) -> Result<Self, NotAMark> {
        let [at, through] = numbers(text)?;
        let through = u64::try_from(through).map_err(|_| NotAMark)?;
        Ok(Self(Ageing {
            at: Timestamp(at),
            through,
        }))
    }
}

/// Exactly `N` whole numbers, one space apart.
fn numbers<const N: usize>(text: &str) -> Result<[i64; N], NotAMark> {
    let parsed: Vec<i64> = text
        .split(' ')
        .map(|number| number.parse::<i64>().map_err(|_| NotAMark))
        .collect::<Result<_, _>>()?;
    parsed.try_into().map_err(|_| NotAMark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_reading_round_trips_through_its_text() {
        let pending = StoredPending {
            first: Timestamp(1_700_000_000),
            expected: Timestamp(-5),
            watched: Duration::from_secs(900),
            completions: 12,
        };

        let text = pending.to_string();

        assert_eq!(text, "1700000000 -5 900 12");
        assert_eq!(text.parse(), Ok(pending));
    }

    #[test]
    fn text_that_is_not_four_whole_numbers_is_refused() {
        for text in [
            "",
            "1 2 3",
            "1 2 3 4 5",
            "1 2 -3 4",
            "1 2 3 -4",
            "a 2 3 4",
            "1  2 3 4",
        ] {
            assert_eq!(text.parse::<StoredPending>(), Err(NotAMark), "{text:?}");
        }
    }

    #[test]
    fn an_ageing_round_trips_through_its_text() {
        let ageing = StoredAgeing(Ageing {
            at: Timestamp(-7),
            through: 40,
        });

        assert_eq!(ageing.to_string(), "-7 40");
        assert_eq!("-7 40".parse(), Ok(ageing));
        for text in ["", "1", "1 2 3", "1 -2", "x 2"] {
            assert_eq!(text.parse::<StoredAgeing>(), Err(NotAMark), "{text:?}");
        }
    }
}
