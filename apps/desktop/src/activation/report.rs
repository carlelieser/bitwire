//! The `window.raise` line each attempt to bring a window forward writes. It
//! names windows by label only and says whether a token came, never which.

use tauri::{Manager, Runtime, WebviewWindow};

use super::{Activation, Given, Trigger};

/// The window another one is transient for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parent {
    None,
    /// By its label; `other` for a window of no label, such as a dialog.
    Window(String),
}

/// What the system says of a window's transient parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Observed {
    /// The system cannot tell, as off Linux.
    Unknown,
    /// Asking it failed.
    Failed,
    TransientFor(Parent),
}

/// What the attempt did.
pub struct After {
    pub is_raised: bool,
    /// Whether it asked for attention.
    pub has_urgency_hint: bool,
}

/// The windows' state as the attempt starts.
pub struct Before {
    /// Each open window's label and whether it is active, by label.
    active: Vec<(String, Option<bool>)>,
    observed: Observed,
}

impl Before {
    pub fn of<R: Runtime>(window: &WebviewWindow<R>, observed: Observed) -> Self {
        let mut active: Vec<(String, Option<bool>)> = window
            .webview_windows()
            .into_iter()
            .map(|(label, open)| (label, open.is_focused().ok()))
            .collect();
        active.sort();
        Self { active, observed }
    }

    pub fn line(&self, label: &str, activation: &Activation, after: &After) -> String {
        let transient_for = match &self.observed {
            Observed::Unknown => UNKNOWN,
            Observed::Failed => FAILED,
            Observed::TransientFor(Parent::None) => "none",
            Observed::TransientFor(Parent::Window(label)) => label,
        };
        format!(
            "debug window.raise window={label} trigger={} token={} active={} has_urgency_hint={} transient_for={transient_for} outcome={}",
            activation.trigger.name(),
            match activation.given {
                Given::Token(_) => "true",
                Given::Rejected => "rejected",
                Given::None => "false",
            },
            self.active_list(),
            after.has_urgency_hint,
            if after.is_raised { "ok" } else { "failed" },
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

/// The line a start writes when it refused the token it was given (A-114):
/// only the process that refused one says `rejected`. It is written before
/// the process knows whether it is the first start; a second one then hands
/// nothing over, so the running instance's raise line says `token=false`.
pub fn start_line(given: &Given) -> Option<&'static str> {
    matches!(given, Given::Rejected).then_some("debug window.start token=rejected")
}

/// The line the check 500 ms after a token raise writes when it asks for
/// attention.
pub fn attention_line(label: &str, trigger: Trigger) -> String {
    format!(
        "info window.attention window={label} trigger={} reason=no_focus_after_500ms",
        trigger.name()
    )
}

const UNKNOWN: &str = "unknown";
const FAILED: &str = "error";
