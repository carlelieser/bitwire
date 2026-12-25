//! `config_not_private` as the process running the engine writes it
//! (P-139): the settings file in full at the person's own terminal, and on
//! any other stderr with the home folder as `~`, as the log writes it
//! (P-166, F-7.3), so the line says where to look; and the system's reason.

use std::fmt;

use bw_core::api::settings::config_not_private_warning;
use bw_core::own_path::{Form, OwnLine, OwnPath};
use bw_private::ConfigState;

/// `config.toml` was read though others may read it.
#[derive(Clone, Debug)]
pub struct ConfigWarning {
    file: OwnPath,
    reason: Option<String>,
}

impl ConfigWarning {
    /// The warning `file` in `state` gives; none when it is private or absent.
    pub(crate) fn of(file: &OwnPath, state: &ConfigState) -> Option<Self> {
        let ConfigState::NotPrivate { reason } = state else {
            return None;
        };
        Some(Self {
            file: file.clone(),
            reason: reason.clone(),
        })
    }
}

impl OwnLine for ConfigWarning {
    fn write_line(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result {
        let form = match form {
            Form::Unnamed => Form::Logged,
            other => other,
        };
        let warning = config_not_private_warning(self.file.shown(form), self.reason.as_deref());
        formatter.write_str(&warning)
    }
}

/// The log's copy.
impl fmt::Display for ConfigWarning {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_line(formatter, Form::Logged)
    }
}

#[cfg(test)]
mod tests {
    use bw_core::location::{Surroundings, locate};
    use bw_core::own_path::{Home, Roots};

    use super::*;

    fn settings_file() -> OwnPath {
        let surroundings = Surroundings {
            config_dir: Some("/home/me/.config/bitwire".into()),
            ..Surroundings::default()
        };
        let location = locate(&surroundings, Some("/home/me/data".as_ref())).expect("a location");
        Roots::new(&location, Home::new(Some("/home/me".into())))
            .config()
            .join("config.toml")
    }

    fn warning(reason: Option<&str>) -> ConfigWarning {
        let state = ConfigState::NotPrivate {
            reason: reason.map(str::to_owned),
        };
        ConfigWarning::of(&settings_file(), &state).expect("a warning")
    }

    #[test]
    fn the_file_is_named_in_full_at_a_terminal_and_with_home_as_a_tilde_elsewhere() {
        let warning = warning(Some("permission denied"));

        assert_eq!(
            warning.on_stderr(true).to_string(),
            "other people on this computer can read bitwire's settings file, /home/me/.config/bitwire/config.toml, and bitwire couldn't make it private: permission denied"
        );
        assert_eq!(
            warning.on_stderr(false).to_string(),
            "other people on this computer can read bitwire's settings file, ~/.config/bitwire/config.toml, and bitwire couldn't make it private: permission denied"
        );
    }

    #[test]
    fn with_no_reason_the_line_ends_at_private() {
        let line = warning(None).on_stderr(true).to_string();

        assert!(line.ends_with("bitwire couldn't make it private"), "{line}");
    }

    #[test]
    fn a_private_or_absent_file_gives_none() {
        assert!(ConfigWarning::of(&settings_file(), &ConfigState::Private).is_none());
        assert!(ConfigWarning::of(&settings_file(), &ConfigState::Absent).is_none());
    }
}
