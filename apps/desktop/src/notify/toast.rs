//! Windows toast XML, groups and dismissals. An Action Center activation
//! carries only the toast's `activation` arguments, possibly to a run that did
//! not show it (ARCHITECTURE §13).

use std::time::Duration;

use super::activation::{DEFAULT_PART, arguments_of};
use super::content::{Kind, Notification, Response};
use super::registration::Reach;

/// From 1601-01-01, where Windows counts time from, to 1970-01-01.
const UNIX_EPOCH_SINCE_1601: Duration = Duration::from_secs(11_644_473_600);

/// Only the run that showed them can answer these; removed at quit and next start.
pub const RUN_GROUP: &str = "run";
/// A later run can answer these.
pub const JOBS_GROUP: &str = "jobs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sweep {
    /// A later run answers the jobs' toasts.
    RunGroup,
    /// With no activator, no later run answers any.
    Everything,
}

pub fn sweep_of(reach: Reach) -> Sweep {
    match reach {
        Reach::ActionCenter => Sweep::RunGroup,
        Reach::ScreenOnly => Sweep::Everything,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dismissal {
    UserCanceled,
    ApplicationHidden,
    TimedOut,
}

pub fn group_of(kind: Kind) -> &'static str {
    if kind.can_outlive_run() {
        JOBS_GROUP
    } else {
        RUN_GROUP
    }
}

/// Activations are foreground ones, so the activator may bring the main window forward.
pub fn xml_of(notification: &Notification) -> String {
    let content = &notification.content;
    let mut texts = format!("<text>{}</text>", escaped(&content.title));
    if !content.body.is_empty() {
        texts.push_str(&format!("<text>{}</text>", escaped(&content.body)));
    }
    let actions: String = content
        .actions
        .iter()
        .map(|action| {
            format!(
                r#"<action content="{}" arguments="{}" activationType="foreground"/>"#,
                escaped(action.label),
                escaped(&arguments_of(notification, action.id, &action.effect))
            )
        })
        .collect();
    format!(
        r#"<toast launch="{}" activationType="foreground"><visual><binding template="ToastGeneric">{texts}</binding></visual><actions>{actions}</actions></toast>"#,
        escaped(&arguments_of(notification, DEFAULT_PART, &content.effect))
    )
}

/// A toast that timed out is in the Action Center, where the activator still hears it.
pub fn response_of(dismissal: Option<Dismissal>) -> Option<Response> {
    (dismissal != Some(Dismissal::TimedOut)).then_some(Response::Closed)
}

/// Windows' `DateTime` counts 100-nanosecond steps from 1601.
pub fn windows_ticks(since_unix_epoch: Duration) -> i64 {
    let since_1601 = since_unix_epoch + UNIX_EPOCH_SINCE_1601;
    i64::try_from(since_1601.as_nanos() / 100).unwrap_or(i64::MAX)
}

/// `LoadXml` refuses characters XML 1.0 has no place for.
fn is_allowed_in_xml(character: char) -> bool {
    let is_control = character < ' ' && !matches!(character, '\t' | '\n' | '\r');
    !is_control && !matches!(character, '\u{FFFE}' | '\u{FFFF}')
}

fn escaped(text: &str) -> String {
    let allowed: String = text
        .chars()
        .filter(|&character| is_allowed_in_xml(character))
        .collect();
    allowed
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
