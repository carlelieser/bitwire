//! Whether a folder or file read back from the system is owner-only, and
//! what to do with a folder that was already there. Pure, so it is tested
//! on every system; each system's layer only reads the facts.

/// Whose a folder, a file or a link is, as the system says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The user Bitwire runs as.
    User,
    /// Another user, or a group such as Administrators.
    Other,
    /// None: the volume keeps no owner (likely FAT32 or exFAT on Windows).
    Missing,
}

/// What the system says of a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub owner: Owner,
    /// Its mode or access list gives nobody else anything.
    pub is_private: bool,
    /// Its mode or access list lets others write in it: what it holds may
    /// be theirs, which no repair of the folder takes back.
    pub others_can_write: bool,
}

/// What becomes of a folder that was already there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Leave,
    /// Make it owner-only: it is the user's, but open to others.
    Repair,
    /// Another user's: never used, never changed.
    Refuse,
    /// No owner at all: its volume cannot keep it private.
    Unkept,
    /// The user's, but others could write in it: refused, never repaired.
    Changeable,
}

pub fn decide(found: Found) -> Verdict {
    match found {
        Found {
            owner: Owner::Other, ..
        } => Verdict::Refuse,
        Found {
            owner: Owner::Missing,
            ..
        } => Verdict::Unkept,
        Found {
            others_can_write: true,
            ..
        } => Verdict::Changeable,
        Found { is_private: true, .. } => Verdict::Leave,
        Found {
            is_private: false, ..
        } => Verdict::Repair,
    }
}

/// A Unix mode gives nobody else anything when it holds no permission bit
/// beyond `requested`, the owner-only mode asked for; fewer is still
/// private, and the type bits of `st_mode` are not access.
pub fn is_owner_only_mode(mode: u32, requested: u32) -> bool {
    mode & 0o777 & !requested == 0
}

/// What Unix says of a folder: its owner, its group and its mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnixFolder {
    pub uid: u32,
    pub gid: u32,
    pub mode: u32,
    /// It has an extended access list: on Linux a POSIX list beyond the
    /// mode's three entries, whose named entries show in the group bits
    /// through the mask (A-167).
    pub has_extended_acl: bool,
}

/// A user, as the system's account database has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    /// The user's primary group.
    pub gid: u32,
}

/// A group, as the system's account database has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// Its members by name; an account whose primary group it is is not
    /// listed.
    pub members: Vec<String>,
}

/// The system's account database. A lookup that fails, or finds no one,
/// answers none.
pub trait Accounts {
    fn user(&self, uid: u32) -> Option<Account>;
    fn group(&self, gid: u32) -> Option<Group>;
}

/// Root's uid, on every Unix.
pub const ROOT: u32 = 0;

/// A Unix folder's group is the user's own private group, as a umask of
/// `002` expects: the folder is the user's (`user`, a uid), its group is
/// the user's primary group, that group is named as the user is, and it
/// has no member but the user. A lookup that fails says it is not. Another
/// account whose primary group it is cannot be seen without reading every
/// account, which this does not do. A folder with an extended access list
/// is never one: its group bits may be another user's entry (A-167).
pub fn is_private_group(folder: UnixFolder, user: u32, accounts: &impl Accounts) -> bool {
    if folder.uid != user || folder.has_extended_acl {
        return false;
    }
    let Some(account) = accounts.user(user) else {
        return false;
    };
    if folder.gid != account.gid {
        return false;
    }
    let Some(group) = accounts.group(folder.gid) else {
        return false;
    };
    group.name == account.name && group.members.iter().all(|member| *member == account.name)
}

/// A Unix folder lets others write in it: anyone may, or its group may and
/// that group is not the user's own private group ([`is_private_group`]).
pub fn lets_others_write_unix(folder: UnixFolder, user: u32, accounts: &impl Accounts) -> bool {
    const GROUP_WRITE: u32 = 0o020;
    const OTHERS_WRITE: u32 = 0o002;
    folder.mode & OTHERS_WRITE != 0
        || (folder.mode & GROUP_WRITE != 0 && !is_private_group(folder, user, accounts))
}

/// Others may write in the data folder, or in a thing Bitwire keeps in it,
/// as its mode's own entries say ([`lets_others_write_unix`]). An extended
/// list never makes it theirs: its lists are always Bitwire's to remove, so
/// its group passes as the user's private group by the mode alone (A-167,
/// #594). Read by its base entries, a named entry never shows in its group
/// bits.
pub fn lets_others_write_own(folder: UnixFolder, user: u32, accounts: &impl Accounts) -> bool {
    let unlisted = UnixFolder {
        has_extended_acl: false,
        ..folder
    };
    lets_others_write_unix(unlisted, user, accounts)
}

/// A Unix folder above the data folder keeps it from others when the user
/// (`user`, a uid) or root owns it and nobody else may write in it
/// ([`lets_others_write_unix`]), unless it is sticky, as `/tmp` is: there
/// others may add their own entries but not rename or remove another's.
pub fn is_safe_above(folder: UnixFolder, user: u32, accounts: &impl Accounts) -> bool {
    const STICKY: u32 = 0o1000;
    is_trusted_owner(folder.uid, user)
        && (folder.mode & STICKY != 0 || !lets_others_write_unix(folder, user, accounts))
}

/// A Unix owner, by uid, that may own what is above the data folder, or
/// `config.toml` (#591): the user (`user`, a uid), or root.
pub fn is_trusted_owner(uid: u32, user: u32) -> bool {
    uid == ROOT || uid == user
}

/// A Windows owner, as `S-1-…`, that may own a link above the data folder,
/// or `config.toml` (#591): the user (`user`), SYSTEM, or the
/// Administrators group, which may take any folder's ownership anyway.
pub fn is_trusted_link_owner(owner: &str, user: &str) -> bool {
    const SYSTEM: &str = "S-1-5-18";
    const ADMINISTRATORS: &str = "S-1-5-32-544";
    owner == user || owner == SYSTEM || owner == ADMINISTRATORS
}

/// Who may write in a Windows folder without making it others': the
/// system, the Administrators group, which may take any folder's ownership
/// anyway, and the owner and creator-owner entries, which are the user's.
const TRUSTED: [&str; 4] = ["SY", "BA", "OW", "CO"];

/// The SIDs a Windows folder's access list may let write without making it
/// others': [`TRUSTED`]'s, the user's (`user`, as `S-1-5-…`), and each SID
/// of `expected`, the system's own rendering of the owner-only list Bitwire
/// built. The system writes some SIDs by an alias, such as the built-in
/// Administrator's as `LA`, so the user's entry read back may not be
/// written as `user` is; it is written as in `expected`.
pub fn trusted_sids<'a>(user: &'a str, expected: &'a str) -> Vec<&'a str> {
    let built = split(expected).map(|(_, entries)| entries).unwrap_or_default();
    let sids = built.into_iter().filter_map(|entry| entry.split(';').nth(5));
    TRUSTED.into_iter().chain([user]).chain(sids).collect()
}

/// A Windows access list read back, as SDDL, lets someone write in the
/// folder, or in what it holds, who is not one of `trusted`
/// ([`trusted_sids`]): an allowing entry for another SID, inherited only by
/// what is in it (`IO`) or not, whose rights hold any right to change it.
/// Rights it cannot read are taken as a right to write, and so is a list it
/// cannot read, and no list at all (`NO_ACCESS_CONTROL`), which lets
/// everyone in.
pub fn lets_others_write_list(read: &str, trusted: &[&str]) -> bool {
    let Some((flags, entries)) = split(read) else {
        return true;
    };
    flags.contains("NO_ACCESS_CONTROL")
        || entries.iter().any(|entry| {
            let fields: Vec<&str> = entry.split(';').collect();
            let [kind, _, rights, _, _, sid] = *fields.as_slice() else {
                return true;
            };
            kind != "D" && kind != "OD" && !trusted.contains(&sid) && rights_write(rights)
        })
}

/// SDDL rights, as hex or as two-letter tokens, hold a right to write:
/// to add a file or folder, write attributes, delete, or change the access
/// list or the owner.
fn rights_write(rights: &str) -> bool {
    const WRITE: u32 =
        0x2 | 0x4 | 0x10 | 0x40 | 0x100 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000;
    let mask = match rights.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => token_mask(rights),
    };
    mask.is_none_or(|mask| mask & WRITE != 0)
}

/// The mask of SDDL's two-letter rights, `FRRC` and the like; none for a
/// token this does not know.
fn token_mask(rights: &str) -> Option<u32> {
    let bytes = rights.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
        return None;
    }
    bytes.chunks(2).try_fold(0, |mask, token| {
        let bit = match token {
            b"CC" => 0x1,
            b"DC" => 0x2,
            b"LC" => 0x4,
            b"SW" => 0x8,
            b"RP" => 0x10,
            b"WP" => 0x20,
            b"DT" => 0x40,
            b"LO" => 0x80,
            b"CR" => 0x100,
            b"SD" => 0x1_0000,
            b"RC" => 0x2_0000,
            b"WD" => 0x4_0000,
            b"WO" => 0x8_0000,
            b"GA" => 0x1000_0000,
            b"GX" => 0x2000_0000,
            b"GW" => 0x4000_0000,
            b"GR" => 0x8000_0000,
            b"FA" => 0x1F_01FF,
            b"FR" => 0x12_0089,
            b"FW" => 0x12_0116,
            b"FX" => 0x12_00A0,
            _ => return None,
        };
        Some(mask | bit)
    })
}

/// A Windows access list read back, as SDDL, is owner-only when it is
/// protected (`P`: nothing inherited from above) and holds some of the
/// entries of `expected`, the list asked for, and nothing else. Both texts
/// are the system's own rendering of a descriptor, so a SID it writes as
/// an alias, such as `LA`, is written alike in both; the flags beside `P`,
/// such as `AI`, are not access.
pub fn is_owner_only_list(read: &str, expected: &str) -> bool {
    let (Some((flags, entries)), Some((_, allowed))) = (split(read), split(expected)) else {
        return false;
    };
    flags.contains('P') && !entries.is_empty() && entries.iter().all(|entry| allowed.contains(entry))
}

/// The flags and the entries of an access list: `D:P(A;..)(A;..)`.
fn split(list: &str) -> Option<(&str, Vec<&str>)> {
    let body = list.strip_prefix("D:")?;
    let Some(at) = body.find('(') else {
        return Some((body, Vec::new()));
    };
    let (flags, entries) = body.split_at(at);
    let inner = entries.strip_prefix('(')?.strip_suffix(')')?;
    Some((flags, inner.split(")(").collect()))
}
