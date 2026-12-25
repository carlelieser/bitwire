//! macOS Notification Center bookkeeping. macOS can start Bitwire to deliver a
//! response after it quit, so only job notifications outlive a run
//! (ARCHITECTURE §13).

use std::time::Duration;

use super::activation::{self, DEFAULT_PART};
use super::content::Answer;
use super::notifier::ANSWERABLE;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub id: String,
    /// [`DEFAULT_PART`] for the notification itself, else the button's id.
    pub part: String,
    pub arguments: Option<String>,
    pub age: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivered {
    pub id: String,
    pub arguments: Option<String>,
    pub age: Duration,
}

pub fn part_of_action(action: &str, default_action: &str) -> String {
    let part = if action == default_action {
        DEFAULT_PART
    } else {
        action
    };
    part.to_owned()
}

/// The arguments must be Bitwire's own, for this very notification and part.
pub fn answer_of(heard: &Heard) -> Option<Answer> {
    if heard.age >= ANSWERABLE {
        return None;
    }
    let answer = activation::activation_of(heard.arguments.as_deref()?)?;
    let is_its_own = answer.id == heard.id;
    let is_its_part = activation::part_of(&answer.response) == Some(heard.part.as_str());
    (is_its_own && is_its_part).then_some(answer)
}

impl Delivered {
    pub fn is_kept(&self) -> bool {
        self.age < ANSWERABLE && self.carries_job()
    }

    fn carries_job(&self) -> bool {
        let heard = Heard {
            id: self.id.clone(),
            part: DEFAULT_PART.to_owned(),
            arguments: self.arguments.clone(),
            age: Duration::ZERO,
        };
        answer_of(&heard).is_some_and(|answer| answer.carried.is_some())
    }
}

pub fn gone_at_start(delivered: &[Delivered], this_run: &[String]) -> Vec<String> {
    ids_where(delivered, |shown| {
        !shown.is_kept() && !this_run.contains(&shown.id)
    })
}

pub fn gone_at_quit(delivered: &[Delivered]) -> Vec<String> {
    ids_where(delivered, |shown| !shown.carries_job())
}

pub fn expired(delivered: &[Delivered]) -> Vec<String> {
    ids_where(delivered, |shown| shown.age >= ANSWERABLE)
}

pub fn still_listed(gone: &[String], delivered: &[Delivered]) -> Vec<String> {
    ids_where(delivered, |shown| gone.contains(&shown.id))
}

fn ids_where(delivered: &[Delivered], is_gone: impl Fn(&Delivered) -> bool) -> Vec<String> {
    delivered
        .iter()
        .filter(|shown| is_gone(shown))
        .map(|shown| shown.id.clone())
        .collect()
}

/// Every category is registered at start, since a registration replaces the
/// one before (`wording::BUTTON_SETS`).
pub fn category_of<'a>(button_ids: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let ids: Vec<&str> = button_ids.into_iter().collect();
    (!ids.is_empty()).then(|| ids.join(","))
}

/// A date ahead of the clock counts as now, so a clock set back does not make
/// a notification unanswerable.
pub fn age_of(seconds_since_now: f64) -> Duration {
    let is_past = seconds_since_now < 0.0;
    if !is_past {
        return Duration::ZERO;
    }
    Duration::try_from_secs_f64(-seconds_since_now).unwrap_or(Duration::MAX)
}
