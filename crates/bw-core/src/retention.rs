//! How long finished downloads stay in the history (FEATURES F-3.4,
//! `history.retention`): the setting's text, and which jobs it has run out for.

use std::fmt;
use std::str::FromStr;

use crate::ports::HistoryCut;
use crate::time::Timestamp;

/// The most days a policy keeps history for: a hundred years.
pub const MAX_DAYS: u32 = 36_500;

/// The most items a policy keeps.
pub const MAX_ITEMS: u32 = 1_000_000;

const SECONDS_PER_DAY: i64 = 86_400;

/// What history `history.retention` keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Retention {
    #[default]
    Forever,
    /// Finished jobs for this many days after they finished.
    Days(u32),
    /// The newest this many finished jobs.
    Items(u32),
}

impl Retention {
    /// Which complete jobs this policy has run out for at `now`: those
    /// that started to age more than its days before `now`, or those
    /// beyond its count by the completion order, never by a time. `None`
    /// keeps every job.
    pub fn cut(self, now: Timestamp) -> Option<HistoryCut> {
        match self {
            Self::Forever => None,
            Self::Days(days) => {
                let span = i64::from(days) * SECONDS_PER_DAY;
                Some(HistoryCut::AgedBefore(Timestamp(now.0.saturating_sub(span))))
            }
            Self::Items(items) => Some(HistoryCut::BeyondNewest(items)),
        }
    }
}

impl fmt::Display for Retention {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Forever => formatter.write_str("forever"),
            Self::Days(days) => write!(formatter, "{days}d"),
            Self::Items(items) => write!(formatter, "{items} items"),
        }
    }
}

impl FromStr for Retention {
    type Err = String;

    /// `forever`, `<N>d`, or `<N> items`, in any case.
    fn from_str(text: &str) -> Result<Self, String> {
        let text = text.trim().to_ascii_lowercase();
        if text == "forever" {
            return Ok(Self::Forever);
        }
        if let Some(days) = text.strip_suffix('d') {
            return count(days, MAX_DAYS).map(Self::Days);
        }
        match text.strip_suffix(" items") {
            Some(items) => count(items, MAX_ITEMS).map(Self::Items),
            None => Err("must be \"forever\", such as \"30d\", or such as \"500 items\"".to_owned()),
        }
    }
}

fn count(digits: &str, most: u32) -> Result<u32, String> {
    let number = digits
        .parse::<u32>()
        .map_err(|_| "has a count that is not a whole number")?;
    if (1..=most).contains(&number) {
        return Ok(number);
    }
    Err(format!("must keep from 1 to {most}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trips() {
        for text in ["forever", "30d", "500 items"] {
            assert_eq!(text.parse::<Retention>().expect("parses").to_string(), text);
        }
        assert_eq!(" 7D ".parse(), Ok(Retention::Days(7)));
        assert_eq!("1 ITEMS".parse(), Ok(Retention::Items(1)));
    }

    #[test]
    fn text_outside_the_forms_or_range_is_refused() {
        for text in [
            "",
            "0d",
            "36501d",
            "0 items",
            "1000001 items",
            "d",
            "5",
            "5 item",
            "-3d",
            "5days",
        ] {
            assert!(text.parse::<Retention>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn days_cut_at_their_span_before_now() {
        let now = Timestamp(10 * SECONDS_PER_DAY);

        let cut = Retention::Days(2).cut(now);

        assert_eq!(cut, Some(HistoryCut::AgedBefore(Timestamp(8 * SECONDS_PER_DAY))));
        let at_the_start = Retention::Days(MAX_DAYS).cut(Timestamp(i64::MIN + 1));
        assert_eq!(at_the_start, Some(HistoryCut::AgedBefore(Timestamp(i64::MIN))));
    }

    #[test]
    fn items_cut_beyond_their_count_and_forever_keeps_all() {
        assert_eq!(
            Retention::Items(2).cut(Timestamp(0)),
            Some(HistoryCut::BeyondNewest(2))
        );
        assert_eq!(Retention::Forever.cut(Timestamp(i64::MAX)), None);
    }
}
