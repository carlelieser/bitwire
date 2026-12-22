//! How long finished downloads stay in the history (FEATURES F-3.4,
//! `history.retention`): the setting's text, which jobs it has run out for,
//! and how far a wall clock is trusted to have moved.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use crate::ids::JobId;
use crate::time::Timestamp;

/// The most days a policy keeps history for: a hundred years.
pub const MAX_DAYS: u32 = 36_500;

/// The most items a policy keeps.
pub const MAX_ITEMS: u32 = 1_000_000;

const SECONDS_PER_DAY: i64 = 86_400;

/// How far, beyond the time that passed on the monotonic clock, the wall
/// clock may be believed to have moved at once. A clock set forward is
/// taken in at this pace, so a wrong date cannot age the history in one step.
const CATCH_UP: Duration = Duration::from_secs(3_600);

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

/// A finished job, when it finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finished {
    pub at: Timestamp,
    pub job: JobId,
}

impl Retention {
    /// The jobs of `finished` this policy has run out for at `now`, the
    /// oldest first. A job is out of days when it finished more than that
    /// many days before `now`; one that finished after `now` is not.
    pub fn expired(self, finished: &[Finished], now: Timestamp) -> Vec<JobId> {
        let mut oldest_first: Vec<Finished> = finished.to_vec();
        oldest_first.sort_unstable_by_key(|entry| (entry.at.0, entry.job));
        match self {
            Self::Forever => Vec::new(),
            Self::Days(days) => {
                let span = i64::from(days) * SECONDS_PER_DAY;
                let is_old = |entry: &&Finished| now.0.saturating_sub(entry.at.0) > span;
                oldest_first
                    .iter()
                    .filter(is_old)
                    .map(|entry| entry.job)
                    .collect()
            }
            Self::Items(items) => {
                let excess = oldest_first.len().saturating_sub(items as usize);
                oldest_first.iter().take(excess).map(|entry| entry.job).collect()
            }
        }
    }
}

/// The time to measure age by, given the time `previous` it was last judged
/// to be, the `elapsed` time on the monotonic clock since, and the `wall`
/// clock now: the wall clock, unless it ran ahead of what elapsed by more
/// than a catch-up allowance. One that ran behind is believed, so a clock
/// set back keeps history rather than ages it.
pub fn trusted(previous: Timestamp, elapsed: Duration, wall: Timestamp) -> Timestamp {
    let reach = (elapsed + CATCH_UP).as_secs();
    let reach = i64::try_from(reach).unwrap_or(i64::MAX);
    Timestamp(wall.0.min(previous.0.saturating_add(reach)))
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

    fn finished(at: i64, low: u64) -> Finished {
        Finished {
            at: Timestamp(at),
            job: JobId::from_parts(0, u128::from(low)),
        }
    }

    fn ids(list: &[Finished]) -> Vec<JobId> {
        list.iter().map(|entry| entry.job).collect()
    }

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
    fn days_run_out_strictly_after_their_span() {
        let day = SECONDS_PER_DAY;
        let list = [finished(0, 1), finished(1, 2), finished(2 * day, 3)];

        let expired = Retention::Days(2).expired(&list, Timestamp(2 * day));
        assert_eq!(expired, ids(&list[..0]));
        let expired = Retention::Days(2).expired(&list, Timestamp(2 * day + 1));
        assert_eq!(expired, ids(&list[..1]));
        let expired = Retention::Days(1).expired(&list, Timestamp(2 * day + 2));
        assert_eq!(expired, ids(&list[..2]));
    }

    #[test]
    fn a_job_finished_after_now_is_not_old() {
        let list = [finished(1_000, 1)];

        assert!(Retention::Days(1).expired(&list, Timestamp(0)).is_empty());
    }

    #[test]
    fn items_drop_the_oldest_beyond_the_count() {
        let list = [finished(30, 3), finished(10, 1), finished(20, 2), finished(20, 9)];

        let expired = Retention::Items(2).expired(&list, Timestamp(0));

        assert_eq!(expired, vec![list[1].job, list[2].job]);
        assert!(Retention::Items(4).expired(&list, Timestamp(0)).is_empty());
        assert!(Retention::Forever.expired(&list, Timestamp(i64::MAX)).is_empty());
    }

    #[test]
    fn the_wall_clock_is_trusted_while_it_keeps_pace() {
        let wall = Timestamp(10_000 + 600);

        assert_eq!(trusted(Timestamp(10_000), Duration::from_secs(600), wall), wall);
    }

    #[test]
    fn a_clock_set_forward_is_taken_in_at_the_catch_up_pace() {
        let year = Timestamp(10_000 + 365 * 86_400);

        let step = trusted(Timestamp(10_000), Duration::from_secs(900), year);

        assert_eq!(step, Timestamp(10_000 + 900 + 3_600));
    }

    #[test]
    fn a_clock_set_back_is_believed() {
        let back = Timestamp(5_000);

        assert_eq!(trusted(Timestamp(10_000), Duration::from_secs(900), back), back);
    }
}
