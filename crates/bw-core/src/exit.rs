//! How `bitwired` ends when it refuses to start, so the shell can tell why
//! without reading what it printed, and the line it prints first for a
//! client to read the refusal by.

use serde::{Deserialize, Serialize};

/// What starts the line [`Refused`] is written on.
const MARK: &str = "bitwired: refused: ";
/// The longest reason the marked line holds, in characters; a longer one is
/// cut there and ends with `…`. Encoded, at most 6 bytes a character, the
/// line stays within the 8 KiB of stderr a client keeps.
pub const REASON_CAP: usize = 1024;

/// Another engine holds the data folder.
pub const ALREADY_RUNNING: u8 = 3;
/// The database was written by a newer engine. `EX_DATAERR` of `sysexits.h`.
pub const NEWER_DATABASE: u8 = 65;
/// A settings layer holds a value the engine refuses (ARCHITECTURE §12.4).
/// `EX_CONFIG` of `sysexits.h`; it is not `bitwire`'s `4`, checksum mismatch.
pub const INVALID_SETTINGS: u8 = 78;
/// The managed policy cannot be read or holds a value the engine refuses
/// (ARCHITECTURE §12.4). Not a `sysexits.h` code; it follows `EX_CONFIG`, as
/// the person to act is an administrator, not the user.
pub const INVALID_POLICY: u8 = 79;

/// A refused start, told by its exit status alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    AlreadyRunning,
    NewerDatabase,
    InvalidSettings,
    /// `config.toml` holds the value refused, or is not TOML, so setting it
    /// aside lets the engine start. It ends with [`INVALID_SETTINGS`], so
    /// only the marked line tells it from [`Refusal::InvalidSettings`].
    InvalidConfigFile,
    InvalidPolicy,
    /// A kind a newer `bitwired` writes that this version does not know.
    #[serde(other)]
    Unknown,
}

impl Refusal {
    /// The refusal `bitwired` ends with `status` for; none for any other status.
    pub fn of_status(status: i32) -> Option<Self> {
        let code = u8::try_from(status).ok()?;
        match code {
            ALREADY_RUNNING => Some(Self::AlreadyRunning),
            NEWER_DATABASE => Some(Self::NewerDatabase),
            INVALID_SETTINGS => Some(Self::InvalidSettings),
            INVALID_POLICY => Some(Self::InvalidPolicy),
            _ => None,
        }
    }
}

/// Why `bitwired` refused to start: the line it writes first on stderr,
/// before its notices and warnings, so a client reads it by its place and
/// never takes another line for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    /// None for a refusal no exit status tells apart.
    pub kind: Option<Refusal>,
    /// The reason only, such as the setting and the rule it breaks.
    pub reason: String,
}

impl Refused {
    /// The marked line, without its line break: one line whatever the
    /// reason holds, as the encoding escapes its line breaks, with the
    /// reason cut to [`REASON_CAP`].
    pub fn line(&self) -> String {
        let capped = Self {
            kind: self.kind,
            reason: capped(&self.reason),
        };
        let fields = serde_json::to_string(&capped).expect("a refusal always encodes");
        format!("{MARK}{fields}")
    }

    /// The refusal `said` opens with, and what it said after it; none, and
    /// all of `said`, when its first line is not the marked one.
    pub fn read(said: &str) -> (Option<Self>, &str) {
        let (first, rest) = said.split_once('\n').unwrap_or((said, ""));
        let fields = first.trim_end().strip_prefix(MARK);
        match fields.and_then(|fields| serde_json::from_str(fields).ok()) {
            Some(refused) => (Some(refused), rest),
            None => (None, said),
        }
    }
}

fn capped(reason: &str) -> String {
    match reason.char_indices().nth(REASON_CAP) {
        Some((end, _)) => format!("{}…", &reason[..end]),
        None => reason.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_is_told_by_its_status() {
        assert_eq!(Refusal::of_status(3), Some(Refusal::AlreadyRunning));
        assert_eq!(Refusal::of_status(65), Some(Refusal::NewerDatabase));
        assert_eq!(Refusal::of_status(78), Some(Refusal::InvalidSettings));
        assert_eq!(Refusal::of_status(79), Some(Refusal::InvalidPolicy));
        assert_eq!(Refusal::of_status(1), None);
        assert_eq!(Refusal::of_status(-1), None);
    }

    fn settings(reason: &str) -> Refused {
        Refused {
            kind: Some(Refusal::InvalidSettings),
            reason: reason.into(),
        }
    }

    #[test]
    fn a_refusal_is_read_from_the_first_line_only() {
        let refused = settings("config.toml: line 1\n  per_jobs is not a setting");
        let said = format!("{}\nbitwired: warning: x\n", refused.line());
        let late = format!(
            "bitwired: notice: /a/config.toml is not read\n{}\n",
            refused.line()
        );

        assert_eq!(Refused::read(&said), (Some(refused), "bitwired: warning: x\n"));
        assert_eq!(Refused::read(&late), (None, late.as_str()));
        assert_eq!(Refused::read("bitwired: invalid settings: x\n").0, None);
    }

    #[test]
    fn a_reason_that_holds_a_marked_line_stays_inside_its_own() {
        let forged = Refused {
            kind: Some(Refusal::NewerDatabase),
            reason: "forged".into(),
        };
        let refused = settings(&format!("x\n{}\n", forged.line()));
        let said = format!(
            "{}\nbitwired: invalid settings: {}\n",
            refused.line(),
            refused.reason
        );

        assert!(!refused.line().contains('\n'), "{}", refused.line());
        assert_eq!(Refused::read(&said).0, Some(refused));
    }

    #[test]
    fn a_long_reason_is_cut_so_its_line_stays_within_what_a_client_keeps() {
        let refused = settings(&"\u{1}".repeat(100_000));

        let line = refused.line();

        assert!(line.len() <= 8 * 1024, "{} bytes", line.len());
        let read = Refused::read(&line).0.expect("the line reads back");
        assert_eq!(read.kind, Some(Refusal::InvalidSettings));
        assert_eq!(read.reason, format!("{}…", "\u{1}".repeat(REASON_CAP)));
    }

    #[test]
    fn a_kind_this_version_does_not_know_keeps_its_reason() {
        let said = "bitwired: refused: {\"kind\":\"disk_full\",\"reason\":\"/d: no space\"}\n";

        let read = Refused::read(said).0.expect("a refusal");

        assert_eq!(read.kind, Some(Refusal::Unknown));
        assert_eq!(read.reason, "/d: no space");
    }
}
