//! What a notification's activation carries back to the shell, as one line
//! of words: the notification's id, the part activated, and for a job's
//! notification the verb and the job, so that a run that did not show it
//! can act on it (ARCHITECTURE §13). Windows hands them back as a toast's
//! arguments; on macOS the content holds them under each part's id. The
//! words come from outside the process and are taken only in exactly the
//! form given here.

use super::carried;
use super::content::{Answer, Effect, Notification, Response};
use super::ids;

/// Between the words: the notification's id, the part activated, and for
/// a job's notification the verb and the job.
const SEPARATOR: char = ' ';
/// The part that is the notification itself rather than a button.
pub const DEFAULT_PART: &str = "default";
/// The longest button id an activation may name.
const MAX_PART: usize = 16;

/// `{id} {part}`, and for a job's notification ` {verb} {job}` after them.
pub fn arguments_of(notification: &Notification, part: &str, effect: &Effect) -> String {
    let mut arguments = format!("{}{SEPARATOR}{part}", notification.id);
    let carried = carried::words_of(effect).filter(|_| notification.kind.can_outlive_run());
    if let Some((verb, job)) = carried {
        arguments.push_str(&format!("{SEPARATOR}{verb}{SEPARATOR}{job}"));
    }
    arguments
}

/// Each part of `notification`, the notification itself first, with its arguments.
pub fn parts_of(notification: &Notification) -> Vec<(String, String)> {
    let content = &notification.content;
    let buttons = content.actions.iter().map(|action| (action.id, &action.effect));
    std::iter::once((DEFAULT_PART, &content.effect))
        .chain(buttons)
        .map(|(part, effect)| (part.to_owned(), arguments_of(notification, part, effect)))
        .collect()
}

/// The part `response` names; none for a notification that was closed.
pub fn part_of(response: &Response) -> Option<&str> {
    match response {
        Response::Default => Some(DEFAULT_PART),
        Response::Action(id) => Some(id),
        Response::Closed => None,
    }
}

/// What an activation's arguments answer; `None` for any arguments that are
/// not exactly a notification's of Bitwire's.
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
