//! The command line's words for `config_not_private` (P-139), which
//! `bitwire` and `bitwired` print as a `warning:` line and its `hint:`.

use std::fmt::Display;

/// The `hint:` line's text.
pub const CONFIG_NOT_PRIVATE_HINT: &str = "have its permissions set so only your account can read it.";

/// The `warning:` line's text, naming `path` and ending at "private" when
/// there is no `reason`.
pub fn config_not_private_warning(path: impl Display, reason: Option<&str>) -> String {
    let warning = format!(
        "other people on this computer can read bitwire's settings file, {path}, and bitwire couldn't make it private"
    );
    match reason {
        Some(reason) => format!("{warning}: {reason}"),
        None => warning,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_names_the_file_and_the_reason_and_ends_at_private_without_one() {
        let path = "/home/me/.config/bitwire/config.toml";

        assert_eq!(
            config_not_private_warning(path, Some("permission denied")),
            "other people on this computer can read bitwire's settings file, /home/me/.config/bitwire/config.toml, and bitwire couldn't make it private: permission denied"
        );
        assert_eq!(
            config_not_private_warning(path, None),
            "other people on this computer can read bitwire's settings file, /home/me/.config/bitwire/config.toml, and bitwire couldn't make it private"
        );
    }
}
