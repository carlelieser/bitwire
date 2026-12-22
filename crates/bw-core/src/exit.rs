//! How `bitwired` ends when it refuses to start, so the shell can tell why
//! without reading what it printed, and the one line it prints for a
//! client to read the refusal by.

use serde::{Deserialize, Serialize};

/// What starts the line [`Refused`] is written on.
const MARK: &str = "bitwired: refused: ";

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
    InvalidPolicy,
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

/// Why `bitwired` refused to start, as it says on stderr among its notices
/// and warnings: one marked line a client finds without reading the others.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refused {
    /// None for a refusal no exit status tells apart.
    pub kind: Option<Refusal>,
    /// The reason only, such as the setting and the rule it breaks.
    pub reason: String,
}

impl Refused {
    /// The marked line, without its line break.
    pub fn line(&self) -> String {
        let fields = serde_json::to_string(self).expect("a refusal always encodes");
        format!("{MARK}{fields}")
    }

    /// The refusal among the lines `bitwired` said; none when no line is one.
    pub fn find(said: &str) -> Option<Self> {
        said.lines()
            .filter_map(|line| line.trim_end().strip_prefix(MARK))
            .find_map(|fields| serde_json::from_str(fields).ok())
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

    #[test]
    fn a_refusal_is_found_by_its_mark_among_other_lines() {
        let refused = Refused {
            kind: Some(Refusal::InvalidSettings),
            reason: "config.toml: line 1\n  per_jobs is not a setting".into(),
        };
        let said = format!(
            "bitwired: notice: /a/config.toml is not read\n{}\nbitwired: warning: x\n",
            refused.line()
        );

        assert_eq!(Refused::find(&said), Some(refused));
        assert_eq!(Refused::find("bitwired: invalid settings: x\n"), None);
    }
}
