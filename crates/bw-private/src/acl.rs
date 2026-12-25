//! Extended access lists as the system reads them back: macOS's as
//! `acl_to_text` writes them, Linux's `system.posix_acl_access` as its
//! bytes. Pure, so it is tested on every system; each system's module only
//! reads and removes them.

use crate::{Accounts, ROOT, UnixFolder, is_private_group, is_safe_above, is_trusted_owner};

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

/// The rights that never change what a folder holds or who may. Any other
/// right, including an unknown name, is taken as changing.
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

/// Parses `acl_to_text` output: `user:<uuid>:<name>:<uid>:allow[,<flag>…]:<right>[,<right>…]`
/// after a `!#acl` line. An unreadable line becomes an entry allowing someone
/// else every right, so checks fail closed.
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

/// Deny entries and read-only grants are ignored.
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

const POSIX_GROUP_OBJ: u16 = 0x04;
/// Owner, group, others: the mode's own entries.
const POSIX_BASE: [u16; 3] = [0x01, POSIX_GROUP_OBJ, 0x20];
const POSIX_USER: u16 = 0x02;
const POSIX_GROUP: u16 = 0x08;
const POSIX_MASK: u16 = 0x10;
const POSIX_WRITE: u16 = 0o2;

/// The only version Linux writes.
const POSIX_VERSION: u32 = 2;

/// Layout: a 4-byte version, then 8 bytes per entry (tag, rights, id,
/// little-endian). None when unreadable.
fn posix_entries(bytes: &[u8]) -> Option<Vec<(u16, u16, u32)>> {
    let (version, body) = bytes.split_first_chunk::<4>()?;
    let is_known = u32::from_le_bytes(*version) == POSIX_VERSION;
    if !is_known || !body.len().is_multiple_of(8) {
        return None;
    }
    let entries = body.chunks_exact(8).map(|entry| {
        (
            u16::from_le_bytes([entry[0], entry[1]]),
            u16::from_le_bytes([entry[2], entry[3]]),
            u32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]),
        )
    });
    Some(entries.collect())
}

/// An entry beyond the mode's three, such as a named user's, shows in the
/// group bits through the mask. An unreadable value counts as extended.
pub fn is_extended_posix(bytes: &[u8]) -> bool {
    posix_entries(bytes).is_none_or(|entries| entries.iter().any(|(tag, _, _)| !POSIX_BASE.contains(tag)))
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
    /// An unread list counts as extended, so checks fail closed.
    pub fn is_extended(&self) -> bool {
        match self {
            Self::Absent => false,
            Self::Posix(bytes) => is_extended_posix(bytes),
            Self::Extended(entries) => !entries.is_empty(),
            Self::Unread => true,
        }
    }
}

/// A named POSIX entry that may write counts unless it is the user, root or
/// the user's private group, whatever the mask (the owner may widen it
/// again). Unreadable lists, values and tags count as writable, so checks
/// fail closed (#648).
pub fn list_lets_others_write(list: &AccessList, user: u32, accounts: &impl Accounts) -> bool {
    match list {
        AccessList::Absent => false,
        AccessList::Posix(bytes) => posix_entries(bytes).is_none_or(|entries| {
            entries
                .into_iter()
                .any(|(tag, perm, id)| perm & POSIX_WRITE != 0 && !is_trusted_posix(tag, id, user, accounts))
        }),
        AccessList::Extended(entries) => acl_lets_others_change(entries, &[user, ROOT]),
        AccessList::Unread => true,
    }
}

/// The mode's own entries are decided by the mode, and the mask by the
/// entries it caps.
fn is_trusted_posix(tag: u16, id: u32, user: u32, accounts: &impl Accounts) -> bool {
    let named_group = UnixFolder {
        uid: user,
        gid: id,
        mode: 0,
        has_extended_acl: false,
    };
    match tag {
        POSIX_USER => is_trusted_owner(id, user),
        POSIX_GROUP => is_private_group(named_group, user, accounts),
        POSIX_MASK => true,
        _ => POSIX_BASE.contains(&tag),
    }
}

impl UnixFolder {
    /// An extended or unread list leaves the folder with no private group.
    pub fn with_access_list(self, list: &AccessList) -> Self {
        Self {
            has_extended_acl: list.is_extended(),
            ..self
        }
    }
}

/// True when [`is_safe_above`] passes only because the writable group is the
/// user's private group, so the access list decides: a named entry shows in
/// the group bits through the mask (#566). With the group's write bit clear
/// the mask caps every named entry and the list is not read.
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

/// Removes both lists so nothing made in it inherits an entry (#586). A
/// volume that keeps no lists passes; any other failure is returned, so the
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

/// `mode` with its group bits taken from the group's own entry in the list,
/// not the mask shown there. Unchanged when the list is unreadable or has none.
pub fn posix_base_mode(mode: u32, bytes: &[u8]) -> u32 {
    let group = posix_entries(bytes)
        .and_then(|entries| entries.into_iter().find(|(tag, _, _)| *tag == POSIX_GROUP_OBJ));
    match group {
        Some((_, perm, _)) => (mode & !0o070) | ((u32::from(perm) & 0o7) << 3),
        None => mode,
    }
}
