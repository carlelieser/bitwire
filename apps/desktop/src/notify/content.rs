//! What an OS notification shows, and what each part of it does when the
//! person activates it.

use serde::Deserialize;

/// The events that can notify, each with its own switch (FEATURES §5 "Settings").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Finished,
    Failed,
    Added,
    Clipboard,
}

/// The person's switches, which the windows keep with the client settings.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Switches {
    pub notify_finished: bool,
    pub notify_failed: bool,
    pub notify_added: bool,
    pub notify_clipboard: bool,
}

/// All on, as in the client settings' defaults.
impl Default for Switches {
    fn default() -> Self {
        Self {
            notify_finished: true,
            notify_failed: true,
            notify_added: true,
            notify_clipboard: true,
        }
    }
}

impl Switches {
    pub fn is_on(&self, kind: Kind) -> bool {
        match kind {
            Kind::Finished => self.notify_finished,
            Kind::Failed => self.notify_failed,
            Kind::Added => self.notify_added,
            Kind::Clipboard => self.notify_clipboard,
        }
    }
}

/// What the shell does when a notification or one of its buttons is activated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Brings the main window forward and selects these jobs.
    ShowJobs { ids: Vec<String> },
    /// Opens the finished job's file.
    OpenJob { id: String },
    /// Shows the finished job's file in the file manager.
    RevealJob { id: String },
    /// Brings the main window forward, then adds the links as **Download** does.
    Add { text: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub id: &'static str,
    pub label: &'static str,
    pub effect: Effect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    pub title: String,
    pub body: String,
    /// Buttons, in order; the system may show fewer.
    pub actions: Vec<Action>,
    /// Activating the notification itself.
    pub effect: Effect,
}

/// A notification as the system is asked to show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: String,
    pub content: Content,
}

/// What the person did with a notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    /// One of its buttons, by id.
    Action(String),
    /// The notification itself.
    Default,
    /// Dismissed, or closed some other way; nothing more will come of it.
    Closed,
}

impl Content {
    /// The effect of `response`; none when it was only closed or names no button.
    pub fn effect_of(&self, response: &Response) -> Option<&Effect> {
        match response {
            Response::Default => Some(&self.effect),
            Response::Action(id) => self
                .actions
                .iter()
                .find(|action| action.id == id)
                .map(|action| &action.effect),
            Response::Closed => None,
        }
    }
}
