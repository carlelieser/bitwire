//! The lines bringing a window forward writes: one `window.raise` line for
//! each attempt, a `window.attention` line for a late ask, and a line when
//! the system refuses an ask. Each is a [`Line`], built only here from the
//! shell's own window names, trigger names, and fixed words (#296); it
//! says whether a token came, never which.

use std::fmt;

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

/// A line of the shell's log about a window, which only this module
/// builds, so no other text can be passed as one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line(String);

impl fmt::Display for Line {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A window as a line names it: one of the shell's own by its label, or
/// `other`.
#[derive(Clone, Copy)]
enum Named {
    Main,
    Settings,
    Add,
    Limit,
    Other,
}

impl Named {
    const OWN: [Self; 4] = [Self::Main, Self::Settings, Self::Add, Self::Limit];

    fn of(label: &str) -> Self {
        Self::OWN
            .into_iter()
            .find(|own| own.name() == label)
            .unwrap_or(Self::Other)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Main => crate::window::MAIN,
            Self::Settings => crate::settings_window::LABEL,
            Self::Add => crate::add::window::LABEL,
            Self::Limit => crate::limit_window::LABEL,
            Self::Other => "other",
        }
    }
}

/// The name a line gives the window labelled `label`.
fn named(label: &str) -> &'static str {
    Named::of(label).name()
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

    pub fn line(&self, label: &str, activation: &Activation, after: &After) -> Line {
        let transient_for = match &self.observed {
            Observed::Unknown => UNKNOWN,
            Observed::Failed => FAILED,
            Observed::TransientFor(Parent::None) => "none",
            Observed::TransientFor(Parent::Window(label)) => named(label),
        };
        Line(format!(
            "debug window.raise window={} trigger={} token={} active={} has_urgency_hint={} transient_for={transient_for} outcome={}",
            named(label),
            activation.trigger.name(),
            match activation.given {
                Given::Token(_) => "true",
                Given::Rejected => "rejected",
                Given::None => "false",
            },
            self.active_list(),
            after.has_urgency_hint,
            if after.is_raised { "ok" } else { "failed" },
        ))
    }

    fn active_list(&self) -> String {
        let each: Vec<String> = self
            .active
            .iter()
            .map(|(label, is_active)| {
                format!(
                    "{}:{}",
                    named(label),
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
pub fn attention_line(label: &str, trigger: Trigger) -> Line {
    Line(format!(
        "info window.attention window={} trigger={} reason=no_focus_after_500ms",
        named(label),
        trigger.name()
    ))
}

/// The line when the system refuses to ask for attention for the window
/// labelled `label`.
pub fn cannot_ask_line(label: &str) -> Line {
    Line(format!("the {} window can't ask for attention", named(label)))
}

/// The line when the system refuses to stop asking for attention.
pub fn cannot_stop_asking_line(label: &str) -> Line {
    Line(format!(
        "the {} window can't stop asking for attention",
        named(label)
    ))
}

const UNKNOWN: &str = "unknown";
const FAILED: &str = "error";

#[cfg(test)]
mod tests {
    use super::{
        Activation, After, Before, Observed, Parent, Trigger, attention_line, cannot_ask_line,
        cannot_stop_asking_line,
    };

    /// Each of the raise line's three labels: the window raised, each
    /// open window, and the one it is transient for.
    #[test]
    fn a_raise_line_names_a_window_not_of_the_shell_other_in_each_place() {
        let label = "S3NT1NEL-window";
        let before = Before {
            active: vec![(label.to_owned(), Some(true))],
            observed: Observed::TransientFor(Parent::Window(label.to_owned())),
        };
        let after = After {
            is_raised: true,
            has_urgency_hint: false,
        };

        let written = before
            .line(label, &Activation::by(Trigger::Tray), &after)
            .to_string();

        assert!(!written.contains("S3NT1NEL"), "{written}");
        for named in ["window=other ", "active=other:true ", "transient_for=other "] {
            assert!(written.contains(named), "{named} in {written}");
        }
    }

    #[test]
    fn a_window_not_of_the_shell_is_named_other_never_by_its_label() {
        let label = "S3NT1NEL-window";

        for line in [
            attention_line(label, Trigger::Tray),
            cannot_ask_line(label),
            cannot_stop_asking_line(label),
        ] {
            let written = line.to_string();
            assert!(!written.contains("S3NT1NEL"), "{written}");
            assert!(written.contains("other"), "{written}");
        }
    }

    #[test]
    fn the_shells_own_windows_are_named_by_their_labels() {
        assert_eq!(
            attention_line("settings", Trigger::Shortcut).to_string(),
            "info window.attention window=settings trigger=shortcut reason=no_focus_after_500ms"
        );
        assert_eq!(
            cannot_stop_asking_line("main").to_string(),
            "the main window can't stop asking for attention"
        );
    }
}
