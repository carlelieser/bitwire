//! What the engine keeps of its belief about the wall clock between runs.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use crate::time::Timestamp;

/// The belief as a run leaves it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    /// The trusted time as of the last pass; `None` before any was.
    pub seen: Option<Timestamp>,
    /// The highest trusted time ever believed.
    pub highest: Option<Timestamp>,
    /// A reading ahead of it still watched.
    pub pending: Option<StoredPending>,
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
}

/// Three numbers: the first reading and the expected time, in Unix
/// seconds, and the seconds watched.
impl fmt::Display for StoredPending {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (first, expected) = (self.first.0, self.expected.0);
        write!(formatter, "{first} {expected} {}", self.watched.as_secs())
    }
}

/// The text is not three whole numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAPending;

impl FromStr for StoredPending {
    type Err = NotAPending;

    fn from_str(text: &str) -> Result<Self, NotAPending> {
        let mut numbers = text.split(' ');
        let mut next = || numbers.next().and_then(|number| number.parse::<i64>().ok());
        let (first, expected, watched) = (next(), next(), next());
        let watched = watched.and_then(|seconds| u64::try_from(seconds).ok());
        match (first, expected, watched, next()) {
            (Some(first), Some(expected), Some(watched), None) => Ok(Self {
                first: Timestamp(first),
                expected: Timestamp(expected),
                watched: Duration::from_secs(watched),
            }),
            _ => Err(NotAPending),
        }
    }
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
        };

        let text = pending.to_string();

        assert_eq!(text, "1700000000 -5 900");
        assert_eq!(text.parse(), Ok(pending));
    }

    #[test]
    fn text_that_is_not_three_whole_numbers_is_refused() {
        for text in ["", "1 2", "1 2 3 4", "1 2 -3", "a 2 3", "1  2 3"] {
            assert_eq!(text.parse::<StoredPending>(), Err(NotAPending), "{text:?}");
        }
    }
}
