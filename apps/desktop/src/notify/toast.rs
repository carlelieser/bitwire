//! A Windows toast apart from the system: the XML it is shown from, the
//! group it is shown in, and what comes back when it is activated, from the
//! screen or the Action Center. An activation from the Action Center
//! reaches the shell through its COM activator with nothing but these
//! arguments, possibly in a run that did not show the toast, so a job's
//! toast carries its job (ARCHITECTURE §13). The arguments come from
//! outside the process and are taken only in exactly the form given here.

use std::time::Duration;

use super::carried;
use super::content::{Answer, Effect, Kind, Notification, Response};
use super::ids;
use super::registration::Reach;

/// Between the words of the arguments: the notification's id, the part
/// activated, and for a job's toast the verb and the job.
const SEPARATOR: char = ' ';
/// The part that is the toast itself rather than a button.
const DEFAULT_PART: &str = "default";
/// The longest button id an activation may name.
const MAX_PART: usize = 16;
/// From 1601-01-01, where Windows counts time from, to 1970-01-01.
const UNIX_EPOCH_SINCE_1601: Duration = Duration::from_secs(11_644_473_600);

/// The toasts only the run that showed them can answer, removed when it
/// quits and at the next start.
pub const RUN_GROUP: &str = "run";
/// The toasts of jobs, which a later run can answer.
pub const JOBS_GROUP: &str = "jobs";

/// What leaves the Action Center at start and when Bitwire quits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sweep {
    /// The run group; a later run answers the jobs' toasts.
    RunGroup,
    /// Every toast: with no activator, no later run answers any.
    Everything,
}

pub fn sweep_of(reach: Reach) -> Sweep {
    match reach {
        Reach::ActionCenter => Sweep::RunGroup,
        Reach::ScreenOnly => Sweep::Everything,
    }
}

/// Why a toast left the screen, as Windows says.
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

/// The toast for `notification`. Its activations are foreground ones, so
/// the activator may bring the main window forward.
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

/// `{id} {part}`, and for a job's toast ` {verb} {job}` after them.
fn arguments_of(notification: &Notification, part: &str, effect: &Effect) -> String {
    let mut arguments = format!("{}{SEPARATOR}{part}", notification.id);
    let carried = carried::words_of(effect).filter(|_| notification.kind.can_outlive_run());
    if let Some((verb, job)) = carried {
        arguments.push_str(&format!("{SEPARATOR}{verb}{SEPARATOR}{job}"));
    }
    arguments
}

/// What an activation's arguments answer; `None` for any arguments that are
/// not exactly a toast's of Bitwire's.
pub fn activation_of(arguments: &str) -> Option<Answer> {
    let words: Vec<&str> = arguments.split(SEPARATOR).collect();
    let (id, part, carried) = match words.as_slice() {
        [id, part] => (*id, *part, None),
        [id, part, verb, job] => (*id, *part, Some(carried::effect_of(verb, job)?)),
        _ => return None,
    };
    if !ids::is_valid(id) {
        return None;
    }
    Some(Answer {
        id: id.to_owned(),
        response: response_of_part(part)?,
        carried,
    })
}

fn response_of_part(part: &str) -> Option<Response> {
    if part == DEFAULT_PART {
        return Some(Response::Default);
    }
    let is_word = part.bytes().all(|byte| byte.is_ascii_lowercase());
    let is_button = is_word && (1..=MAX_PART).contains(&part.len());
    is_button.then(|| Response::Action(part.to_owned()))
}

/// What a dismissal comes to. A toast that timed out is in the Action
/// Center, where the activator still hears it; any other dismissal is final.
pub fn response_of(dismissal: Option<Dismissal>) -> Option<Response> {
    (dismissal != Some(Dismissal::TimedOut)).then_some(Response::Closed)
}

/// A time given as its distance from 1970, in the 100-nanosecond steps from
/// 1601 that Windows' `DateTime` counts.
pub fn windows_ticks(since_unix_epoch: Duration) -> i64 {
    let since_1601 = since_unix_epoch + UNIX_EPOCH_SINCE_1601;
    i64::try_from(since_1601.as_nanos() / 100).unwrap_or(i64::MAX)
}

/// Characters XML 1.0 has no place for, which would make `LoadXml` refuse the toast.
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
