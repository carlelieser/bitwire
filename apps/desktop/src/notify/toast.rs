//! A Windows toast apart from the system: the XML it is shown from, and
//! what comes back when it is activated, from the screen or the Action
//! Center. Both name Bitwire's notification, since an activation from the
//! Action Center reaches the shell through its COM activator with nothing
//! but these arguments (ARCHITECTURE §13).

use std::time::Duration;

use super::content::{Notification, Response};

/// Between the notification's id and a button's in the arguments.
const SEPARATOR: char = ' ';
/// From 1601-01-01, where Windows counts time from, to 1970-01-01.
const UNIX_EPOCH_SINCE_1601: Duration = Duration::from_secs(11_644_473_600);

/// Why a toast left the screen, as Windows says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dismissal {
    UserCanceled,
    ApplicationHidden,
    TimedOut,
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
            let arguments = format!("{}{SEPARATOR}{}", notification.id, action.id);
            format!(
                r#"<action content="{}" arguments="{}" activationType="foreground"/>"#,
                escaped(action.label),
                escaped(&arguments)
            )
        })
        .collect();
    format!(
        r#"<toast launch="{}" activationType="foreground"><visual><binding template="ToastGeneric">{texts}</binding></visual><actions>{actions}</actions></toast>"#,
        escaped(&notification.id)
    )
}

/// Which notification an activation's arguments answer, and how; `None`
/// for arguments that are not a toast's of Bitwire's.
pub fn activation_of(arguments: &str) -> Option<(String, Response)> {
    if arguments.is_empty() {
        return None;
    }
    Some(match arguments.split_once(SEPARATOR) {
        Some((id, action)) => (id.to_owned(), Response::Action(action.to_owned())),
        None => (arguments.to_owned(), Response::Default),
    })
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
    let allowed: String = text.chars().filter(|&character| is_allowed_in_xml(character)).collect();
    allowed
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
