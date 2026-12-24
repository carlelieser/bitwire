//! How long finished downloads stay in the history (FEATURES F-3.4,
//! `history.retention`): the setting's text, and which jobs it has run out for.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ports::HistoryCut;
use crate::time::Timestamp;
use crate::trusted_time::Verdict;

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

/// Which complete jobs a policy removes under a verdict on the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// Those a pass removes now.
    pub now: Option<HistoryCut>,
    /// While a wall clock reading ahead is watched, for days: those that
    /// go once it is believed, and the running time still to watch it.
    pub pending: Option<(HistoryCut, Duration)>,
}

impl Retention {
    /// What a pass removes under `verdict`, the retention pass and its
    /// dry run alike. Items go by the completion order alone, so no
    /// reading of the clock holds them; days go by the time `verdict` lets
    /// the history age by, if any.
    pub fn select(self, verdict: Verdict) -> Selection {
        let now = match self {
            Self::Items(items) => Some(HistoryCut::BeyondNewest(items)),
            Self::Forever | Self::Days(_) => verdict.age_by().and_then(|at| self.cut(at)),
        };
        let pending = match (self, verdict) {
            (Self::Days(_), Verdict::Pending(watch)) => {
                self.cut(watch.reading).map(|cut| (cut, watch.remaining))
            }
            _ => None,
        };
        Selection { now, pending }
    }
}

impl fmt::Display for Retention {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Forever => formatter.write_str("forever"),
            Self::Days(days) => write!(formatter, "{days}d"),
            Self::Items(1) => formatter.write_str("1 item"),
            Self::Items(items) => write!(formatter, "{items} items"),
        }
    }
}

impl FromStr for Retention {
    type Err = RetentionRule;

    /// `forever`, `<N>d`, `1 item`, or `<N> items`, in any case.
    fn from_str(text: &str) -> Result<Self, RetentionRule> {
        let text = text.trim().to_ascii_lowercase();
        if text == "forever" {
            return Ok(Self::Forever);
        }
        if let Some(days) = text.strip_suffix('d') {
            return count(days, RetentionUnit::Days).map(Self::Days);
        }
        let items = text.strip_suffix(" items").or_else(|| text.strip_suffix(" item"));
        let items = items.ok_or(RetentionRule::NotARetention)?;
        count(items, RetentionUnit::Items).map(Self::Items)
    }
}

/// What a policy counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum RetentionUnit {
    Days,
    Items,
}

impl RetentionUnit {
    fn most(self) -> u32 {
        match self {
            Self::Days => MAX_DAYS,
            Self::Items => MAX_ITEMS,
        }
    }

    fn range(self) -> CountRange {
        CountRange {
            unit: self,
            min: 1,
            max: self.most(),
        }
    }
}

/// The counts a policy of a unit may keep, from `min` to `max`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CountRange {
    pub unit: RetentionUnit,
    pub min: u32,
    pub max: u32,
}

impl fmt::Display for CountRange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unit = match self.unit {
            RetentionUnit::Days => "days",
            RetentionUnit::Items => "items",
        };
        write!(formatter, "keep from {} to {} {unit}", self.min, self.max)
    }
}

/// The rule a refused `history.retention` broke, so a client can word it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", rename_all = "camelCase")]
pub enum RetentionRule {
    /// Not `forever`, a number of days, or a number of items.
    NotARetention,
    /// The count is not a whole number.
    NotACount,
    /// The count is above the range.
    TooLarge { range: CountRange },
    /// The count is below the range.
    TooSmall { range: CountRange },
}

/// Words that follow the setting's name.
impl fmt::Display for RetentionRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotARetention => formatter.write_str(
                "must be \"forever\", a number of days such as \"30d\", or a number of downloads such as \"500 items\"",
            ),
            Self::NotACount => formatter.write_str("needs a whole number of days or items"),
            Self::TooLarge { range } => write!(formatter, "is too large: {range}"),
            Self::TooSmall { range } => write!(formatter, "is too small: {range}"),
        }
    }
}

impl std::error::Error for RetentionRule {}

fn count(digits: &str, unit: RetentionUnit) -> Result<u32, RetentionRule> {
    let range = unit.range();
    let is_whole = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    if !is_whole {
        return Err(RetentionRule::NotACount);
    }
    // Digits past what a u64 holds are a count far too large.
    let number = digits.parse::<u64>().unwrap_or(u64::MAX);
    if number < u64::from(range.min) {
        return Err(RetentionRule::TooSmall { range });
    }
    u32::try_from(number)
        .ok()
        .filter(|number| *number <= range.max)
        .ok_or(RetentionRule::TooLarge { range })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trips() {
        for text in ["forever", "30d", "1 item", "500 items"] {
            assert_eq!(text.parse::<Retention>().expect("parses").to_string(), text);
        }
        assert_eq!(" 7D ".parse(), Ok(Retention::Days(7)));
        assert_eq!("1 ITEMS".parse(), Ok(Retention::Items(1)));
        assert_eq!("5 item".parse(), Ok(Retention::Items(5)));
        assert_eq!(Retention::Items(1).to_string(), "1 item");
    }

    #[test]
    fn text_outside_the_forms_is_refused_by_the_rule_it_broke() {
        for text in ["", "5", "5days", " items", "500 downloads", "forever and ever"] {
            assert_eq!(
                text.parse::<Retention>(),
                Err(RetentionRule::NotARetention),
                "{text:?}"
            );
        }
        for text in ["d", "-3d", "1.5d", "x items", "1 000 items"] {
            assert_eq!(
                text.parse::<Retention>(),
                Err(RetentionRule::NotACount),
                "{text:?}"
            );
        }
    }

    #[test]
    fn counts_outside_the_range_say_which_way_with_the_range() {
        let days = RetentionUnit::Days.range();
        let items = RetentionUnit::Items.range();
        let refused = [
            ("0d", RetentionRule::TooSmall { range: days }),
            ("36501d", RetentionRule::TooLarge { range: days }),
            (
                "99999999999999999999999d",
                RetentionRule::TooLarge { range: days },
            ),
            ("0 items", RetentionRule::TooSmall { range: items }),
            ("1000001 items", RetentionRule::TooLarge { range: items }),
        ];
        for (text, rule) in refused {
            assert_eq!(text.parse::<Retention>(), Err(rule), "{text:?}");
        }
        assert_eq!(
            RetentionRule::TooLarge { range: days }.to_string(),
            "is too large: keep from 1 to 36500 days"
        );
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
