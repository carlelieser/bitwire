//! The `window.raise` line each attempt to bring a window forward writes. It
//! names windows by label only and says whether a token came, never which.

use tauri::{Manager, Runtime, WebviewWindow};

use super::Activation;

/// The window another one is transient for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parent {
    None,
    /// By its label; `other` for a window of no label, such as a dialog.
    Window(String),
}

/// What the system says of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observed {
    pub urgency_hint: bool,
    pub transient_for: Parent,
}

/// The windows' state as the attempt starts.
pub struct Before {
    /// Each open window's label and whether it is active, by label.
    active: Vec<(String, Option<bool>)>,
    observed: Option<Observed>,
}

impl Before {
    pub fn of<R: Runtime>(window: &WebviewWindow<R>, observed: Option<Observed>) -> Self {
        let mut active: Vec<(String, Option<bool>)> = window
            .webview_windows()
            .into_iter()
            .map(|(label, open)| (label, open.is_focused().ok()))
            .collect();
        active.sort();
        Self { active, observed }
    }

    pub fn line(&self, label: &str, activation: &Activation, is_done: bool) -> String {
        let (urgency_hint, transient_for) = match &self.observed {
            Some(observed) => (
                observed.urgency_hint.to_string(),
                parent_name(&observed.transient_for),
            ),
            None => (UNKNOWN.to_owned(), UNKNOWN),
        };
        format!(
            "debug window.raise window={label} trigger={} token={} active={} urgency_hint={urgency_hint} transient_for={transient_for} outcome={}",
            activation.trigger.name(),
            activation.token.is_some(),
            self.active_list(),
            if is_done { "ok" } else { "failed" },
        )
    }

    fn active_list(&self) -> String {
        let each: Vec<String> = self
            .active
            .iter()
            .map(|(label, is_active)| {
                format!(
                    "{label}:{}",
                    is_active.map_or(UNKNOWN.to_owned(), |is| is.to_string())
                )
            })
            .collect();
        each.join(",")
    }
}

const UNKNOWN: &str = "unknown";

fn parent_name(parent: &Parent) -> &str {
    match parent {
        Parent::None => "none",
        Parent::Window(label) => label,
    }
}
