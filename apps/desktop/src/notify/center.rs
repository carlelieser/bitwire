//! Notification Center apart from the system (macOS). Each notification's
//! content holds, under the id of each of its parts, the arguments a
//! Windows toast carries for that part (`activation`). macOS starts Bitwire
//! to deliver a response after it quit, to a run that never showed the
//! notification, so a job's notification can be answered then; everything
//! else is removed at quit and at the next start (ARCHITECTURE §13).

use std::time::Duration;

use super::activation::{self, DEFAULT_PART};
use super::content::Answer;
use super::notifier::ANSWERABLE;

/// A response, as the system delivered it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    /// The request's identifier.
    pub id: String,
    /// [`DEFAULT_PART`] for the notification itself, else the button's id.
    pub part: String,
    /// What the content holds under that part, if a string.
    pub arguments: Option<String>,
    /// How long ago the system delivered the notification.
    pub age: Duration,
}

/// A notification the system still lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivered {
    pub id: String,
    /// What the content holds under [`DEFAULT_PART`], if a string.
    pub arguments: Option<String>,
    pub age: Duration,
}

/// The part a response's action names: the notification itself for the
/// system's `default_action`, else the button with that id.
pub fn part_of_action(action: &str, default_action: &str) -> String {
    let part = if action == default_action {
        DEFAULT_PART
    } else {
        action
    };
    part.to_owned()
}

/// What `heard` answers: the arguments must be exactly Bitwire's, for this
/// very notification and part, and within the time it can be answered.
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
    /// Whether a later run can still answer it: a job's notification, as its
    /// own arguments say, within the time it can be answered.
    pub fn is_kept(&self) -> bool {
        self.age < ANSWERABLE && self.carries_job()
    }

    /// Whether its own arguments carry a job, however old it is.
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

/// What the start sweep removes: what no later run can answer, other than
/// what `this_run` showed and still waits on.
pub fn gone_at_start(delivered: &[Delivered], this_run: &[String]) -> Vec<String> {
    ids_where(delivered, |shown| {
        !shown.is_kept() && !this_run.contains(&shown.id)
    })
}

/// What quitting removes: whatever carries no job, however old, since no
/// later run can answer it.
pub fn gone_at_quit(delivered: &[Delivered]) -> Vec<String> {
    ids_where(delivered, |shown| !shown.carries_job())
}

/// What can no longer be answered, by when the system delivered it.
pub fn expired(delivered: &[Delivered]) -> Vec<String> {
    ids_where(delivered, |shown| shown.age >= ANSWERABLE)
}

/// Which of `gone` the center still lists.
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

/// The category a notification with these buttons is shown in, named by
/// their ids; none without buttons. Every category is registered at start,
/// since a registration replaces the one before (`wording::BUTTON_SETS`).
pub fn category_of<'a>(button_ids: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let ids: Vec<&str> = button_ids.into_iter().collect();
    (!ids.is_empty()).then(|| ids.join(","))
}

/// How long ago something happened that the system dates
/// `seconds_since_now` (negative for the past). A date ahead of the clock
/// counts as now, so a clock set back does not make it unanswerable; one
/// too far back to count is as old as can be.
pub fn age_of(seconds_since_now: f64) -> Duration {
    let is_past = seconds_since_now < 0.0;
    if !is_past {
        return Duration::ZERO;
    }
    Duration::try_from_secs_f64(-seconds_since_now).unwrap_or(Duration::MAX)
}
