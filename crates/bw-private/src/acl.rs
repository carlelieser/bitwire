//! Extended access lists as the system reads them back: macOS's as
//! `acl_to_text` writes them, Linux's `system.posix_acl_access` as its
//! bytes. Pure, so it is tested on every system; each system's module only
//! reads and removes them (A-167).

use crate::{Accounts, UnixFolder, is_safe_above};

/// Who a macOS entry is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Principal {
    /// A user, by uid.
    User(u32),
    /// A group, `everyone` included, or a user the system gave no uid for.
    Other,
}

/// One entry of a macOS extended access list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AclEntry {
    pub principal: Principal,
    pub is_allow: bool,
    /// Its rights by `acl_to_text`'s names, such as `write` or `delete_child`.
    pub rights: Vec<String>,
}

/// The rights that never change what a folder holds or who may: every
/// other right, a name this does not know included, is taken as one that
/// does, such as `write` (add a file), `append` (add a folder),
/// `delete_child`, `delete`, `writeattr`, `writesecurity` and `chown`.
const UNCHANGING: [&str; 9] = [
    "read",
    "list",
    "execute",
    "search",
    "readattr",
    "readextattr",
    "readsecurity",
    "writeextattr",
    "synchronize",
];

/// The entries of `text`, as `acl_to_text` writes them:
/// `user:<uuid>:<name>:<uid>:allow[,<flag>…]:<right>[,<right>…]`, after a
/// `!#acl` line. A line it cannot read is an entry that allows someone
/// else every right, so a check of it fails closed.
pub fn parse_acl_text(text: &str) -> Vec<AclEntry> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("!#acl"))
        .map(|line| acl_entry(line).unwrap_or_else(unreadable))
        .collect()
}

fn acl_entry(line: &str) -> Option<AclEntry> {
    let fields: Vec<&str> = line.split(':').collect();
    if fields.len() < 6 {
        return None;
    }
    let [tag, .., id, kind, rights] = fields.as_slice() else {
        return None;
    };
    let principal = match (*tag, id.parse::<u32>()) {
        ("user", Ok(uid)) => Principal::User(uid),
        _ => Principal::Other,
    };
    let is_allow = match kind.split(',').next() {
        Some("allow") => true,
        Some("deny") => false,
        _ => return None,
    };
    let rights = rights.split(',').map(str::to_owned).collect();
    Some(AclEntry {
        principal,
        is_allow,
        rights,
    })
}

fn unreadable() -> AclEntry {
    AclEntry {
        principal: Principal::Other,
        is_allow: true,
        rights: vec!["unknown".to_owned()],
    }
}

/// A folder above the data folder lets others change the path below it
/// when its list allows a right that changes it ([`UNCHANGING`]) to anyone
/// but `trusted`, inherited or not. Deny entries, and grants of rights that
/// only read, are passed over.
pub fn acl_lets_others_change(entries: &[AclEntry], trusted: &[u32]) -> bool {
    entries.iter().any(|entry| {
        let is_trusted = matches!(entry.principal, Principal::User(uid) if trusted.contains(&uid));
        let is_changing = entry
            .rights
            .iter()
            .any(|right| !UNCHANGING.contains(&right.as_str()));
        entry.is_allow && !is_trusted && is_changing
    })
}

/// The tag of the group's own POSIX entry.
const POSIX_GROUP_OBJ: u16 = 0x04;
/// The tags of the mode's own three POSIX entries: the owner, the group,
/// others.
const POSIX_BASE: [u16; 3] = [0x01, POSIX_GROUP_OBJ, 0x20];

/// `system.posix_acl_access`'s version, the only one Linux writes.
const POSIX_VERSION: u32 = 2;

/// The tag and rights of each entry of a `system.posix_acl_access` value:
/// a 4-byte version, then 8 bytes an entry (tag, rights, id,
/// little-endian). None for a value it cannot read.
fn posix_entries(bytes: &[u8]) -> Option<Vec<(u16, u16)>> {
    let (version, body) = bytes.split_first_chunk::<4>()?;
    let is_known = u32::from_le_bytes(*version) == POSIX_VERSION;
    if !is_known || !body.len().is_multiple_of(8) {
        return None;
    }
    let entries = body.chunks_exact(8).map(|entry| {
        (
            u16::from_le_bytes([entry[0], entry[1]]),
            u16::from_le_bytes([entry[2], entry[3]]),
        )
    });
    Some(entries.collect())
}

/// A `system.posix_acl_access` value holds an entry beyond the mode's own
/// three, such as a named user's, which shows in the group bits through the
/// mask; one it cannot read is taken as holding one.
pub fn is_extended_posix(bytes: &[u8]) -> bool {
    posix_entries(bytes).is_none_or(|entries| entries.iter().any(|(tag, _)| !POSIX_BASE.contains(tag)))
}

/// A folder's access list as reading it went: Linux's
/// `system.posix_acl_access`, or macOS's extended list (#566).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessList {
    /// It has none, or its volume keeps none (`ENODATA`, `ENOTSUP`).
    Absent,
    /// Linux's value, as its bytes.
    Posix(Vec<u8>),
    /// macOS's entries.
    Extended(Vec<AclEntry>),
    /// It could not be read, for any other reason.
    Unread,
}

impl AccessList {
    /// It holds an entry beyond the mode's three; one that could not be
    /// read is taken as holding one, so a check of it fails closed.
    pub fn is_extended(&self) -> bool {
        match self {
            Self::Absent => false,
            Self::Posix(bytes) => is_extended_posix(bytes),
            Self::Extended(entries) => !entries.is_empty(),
            Self::Unread => true,
        }
    }
}

impl UnixFolder {
    /// This folder with what its access list says: one that holds an entry
    /// beyond the mode's three, or could not be read, has no private group.
    pub fn with_access_list(self, list: &AccessList) -> Self {
        Self {
            has_extended_acl: list.is_extended(),
            ..self
        }
    }
}

/// A folder above the data folder passes [`is_safe_above`] only because
/// its group, which may write, is the user's own private group: only then
/// does its access list decide, as a named entry that may write shows in
/// the group bits through the mask (#566). With the group's write bit
/// clear the mask caps every named entry, and the list is not read.
pub fn is_decided_by_access_list(folder: UnixFolder, user: u32, accounts: &impl Accounts) -> bool {
    let unlisted = UnixFolder {
        has_extended_acl: false,
        ..folder
    };
    let listed = UnixFolder {
        has_extended_acl: true,
        ..folder
    };
    is_safe_above(unlisted, user, accounts) && !is_safe_above(listed, user, accounts)
}

/// One of the two POSIX lists a Linux thing may have.
#[cfg(any(test, target_os = "linux"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PosixList {
    /// `system.posix_acl_access`: who may use the thing itself.
    Access,
    /// `system.posix_acl_default`: what a folder passes to what is made in
    /// it.
    Default,
}

/// How removing one POSIX list went.
#[cfg(any(test, target_os = "linux"))]
#[derive(Debug)]
pub(crate) enum Removal {
    /// Removed, or the thing had none (`ENODATA`).
    Removed,
    /// Its volume keeps no lists (`ENOTSUP`).
    Unkept,
    /// Any other failure.
    Failed(std::io::Error),
}

/// Removes both POSIX lists of a thing, each with `remove`, so nothing made
/// in it inherits an entry (A-167, #586). A volume that keeps no lists
/// passes; any other failure stops the removal and is returned, so the
/// repair fails closed.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn remove_posix_lists(mut remove: impl FnMut(PosixList) -> Removal) -> std::io::Result<()> {
    for list in [PosixList::Access, PosixList::Default] {
        if let Removal::Failed(error) = remove(list) {
            return Err(error);
        }
    }
    Ok(())
}

/// `mode` with its group bits as the group's own entry of the POSIX list
/// `bytes` gives them, not the mask a list shows there; `mode` as it is
/// when the list cannot be read or has no such entry.
pub fn posix_base_mode(mode: u32, bytes: &[u8]) -> u32 {
    let group =
        posix_entries(bytes).and_then(|entries| entries.into_iter().find(|(tag, _)| *tag == POSIX_GROUP_OBJ));
    match group {
        Some((_, perm)) => (mode & !0o070) | ((u32::from(perm) & 0o7) << 3),
        None => mode,
    }
}
