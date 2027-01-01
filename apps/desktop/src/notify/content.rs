//! What an OS notification shows, and what each part of it does when activated.

use serde::Deserialize;

/// Every event has its own switch except `NotAdded`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Finished,
    Failed,
    Added,
    /// Rows an add left out, which no switch can silence.
    NotAdded,
    Clipboard,
}

impl Kind {
    /// Only a job's notification carries what a later run needs to act on it.
    pub fn can_outlive_run(self) -> bool {
        matches!(self, Self::Finished | Self::Failed)
    }

    /// The main window shows it when it next opens, even if the system shows no notification.
    pub fn must_reach(self) -> bool {
        self == Self::NotAdded
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Switches {
    pub notify_finished: bool,
    pub notify_failed: bool,
    pub notify_added: bool,
    pub notify_clipboard: bool,
}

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
            Kind::NotAdded => true,
            Kind::Clipboard => self.notify_clipboard,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    ShowJobs { ids: Vec<String> },
    OpenJob { id: String },
    RevealJob { id: String },
    Add { text: String },
}

impl Effect {
    /// A run that a notification started has not connected to the engine yet.
    pub fn needs_engine(&self) -> bool {
        matches!(self, Self::OpenJob { .. } | Self::RevealJob { .. })
    }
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
    /// The system may show fewer.
    pub actions: Vec<Action>,
    pub effect: Effect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: String,
    pub kind: Kind,
    pub content: Content,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    /// A button, by id.
    Action(String),
    Default,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub id: String,
    pub response: Response,
    pub carried: Option<Effect>,
    pub given: crate::activation::Given,
}

impl Answer {
    pub fn in_run(id: String, response: Response) -> Self {
        Self {
            id,
            response,
            carried: None,
            given: crate::activation::Given::None,
        }
    }

    pub fn with_given(id: String, response: Response, given: crate::activation::Given) -> Self {
        Self {
            id,
            response,
            carried: None,
            given,
        }
    }
}

impl Content {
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
