use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use crate::ports::Ageing;
use crate::time::Timestamp;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    pub seen: Option<Timestamp>,
    pub highest: StoredHighest,
    pub pending: Option<StoredPending>,
    pub ageing: Option<Ageing>,
    pub read: LastRead,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LastRead {
    #[default]
    Absent,
    At(Timestamp),
    /// Taken as behind it, as reading none would lower the floor the start is checked against.
    Unreadable,
}

impl LastRead {
    pub fn time(self) -> Option<Timestamp> {
        match self {
            Self::At(time) => Some(time),
            Self::Absent | Self::Unreadable => None,
        }
    }
}

/// An unreadable mark is told apart from an absent one and rebuilt with [`Stored::rebuilt_highest`]
/// before it reaches the core.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoredHighest {
    #[default]
    Absent,
    At(Timestamp),
}

impl StoredHighest {
    pub fn time(self) -> Option<Timestamp> {
        match self {
            Self::At(time) => Some(time),
            Self::Absent => None,
        }
    }
}

impl Stored {
    /// No raw reading is among the inputs: none was believed.
    pub fn rebuilt_highest(&self, latest_ageing_start: Option<Timestamp>) -> Option<Timestamp> {
        let ageing = self.ageing.map(|ageing| ageing.at);
        [self.seen, ageing, latest_ageing_start]
            .into_iter()
            .flatten()
            .max()
    }

    pub(super) fn highest_floor(&self) -> Option<Timestamp> {
        match self.highest {
            StoredHighest::Absent => self.seen,
            StoredHighest::At(highest) => self.seen.max(Some(highest)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoredPending {
    pub first: Timestamp,
    pub expected: Timestamp,
    pub watched: Duration,
    pub completions: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAMark;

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

impl fmt::Display for StoredAgeing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.0.at.0, self.0.through)
    }
}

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
