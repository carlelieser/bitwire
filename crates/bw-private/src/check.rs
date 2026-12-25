//! Pure, so it is tested on every system; each system's layer only reads
//! the facts.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    User,
    /// Another user, or a group such as Administrators.
    Other,
    /// The volume keeps no owner, as FAT32 or exFAT on Windows.
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub owner: Owner,
    pub is_private: bool,
    /// What it holds may be theirs, which no repair of the folder takes back.
    pub others_can_write: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Leave,
    Repair,
    Refuse,
    Unkept,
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

/// Fewer bits than `requested` is still private; the type bits of `st_mode`
/// are not access.
pub fn is_owner_only_mode(mode: u32, requested: u32) -> bool {
    mode & 0o777 & !requested == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnixFolder {
    pub uid: u32,
    pub gid: u32,
    pub mode: u32,
    /// Named entries show in the group bits through the mask.
    pub has_extended_acl: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub gid: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// An account whose primary group it is is not listed.
    pub members: Vec<String>,
}

pub trait Accounts {
    fn user(&self, uid: u32) -> Option<Account>;
    fn group(&self, gid: u32) -> Option<Group>;
}

pub const ROOT: u32 = 0;

/// The group a umask of `002` expects. Accounts that merely have it as
/// primary group are not checked: that would mean reading every account.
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

pub fn lets_others_write_unix(folder: UnixFolder, user: u32, accounts: &impl Accounts) -> bool {
    const GROUP_WRITE: u32 = 0o020;
    const OTHERS_WRITE: u32 = 0o002;
    folder.mode & OTHERS_WRITE != 0
        || (folder.mode & GROUP_WRITE != 0 && !is_private_group(folder, user, accounts))
}

/// On the data folder and what Bitwire keeps in it, extended lists are
/// always Bitwire's to remove (#594).
pub fn lets_others_write_own(folder: UnixFolder, user: u32, accounts: &impl Accounts) -> bool {
    let unlisted = UnixFolder {
        has_extended_acl: false,
        ..folder
    };
    lets_others_write_unix(unlisted, user, accounts)
}

/// Sticky folders such as `/tmp` pass: others may add entries there but not
/// rename or remove another's.
pub fn is_safe_above(folder: UnixFolder, user: u32, accounts: &impl Accounts) -> bool {
    const STICKY: u32 = 0o1000;
    is_trusted_owner(folder.uid, user)
        && (folder.mode & STICKY != 0 || !lets_others_write_unix(folder, user, accounts))
}

/// The user or root may own what is above the data folder, or `config.toml` (#591).
pub fn is_trusted_owner(uid: u32, user: u32) -> bool {
    uid == ROOT || uid == user
}

/// The user, SYSTEM or Administrators may own a link above the data folder,
/// or `config.toml` (#591); Administrators may take any folder's ownership anyway.
pub fn is_trusted_link_owner(owner: &str, user: &str) -> bool {
    const SYSTEM: &str = "S-1-5-18";
    const ADMINISTRATORS: &str = "S-1-5-32-544";
    owner == user || owner == SYSTEM || owner == ADMINISTRATORS
}

/// SDDL aliases that may write without making a folder others': system,
/// Administrators (who may take ownership anyway), owner and creator-owner.
const TRUSTED: [&str; 4] = ["SY", "BA", "OW", "CO"];

/// The system may write the user's SID as an alias such as `LA`, so the
/// entry read back can differ from `user`; `expected` has that rendering.
pub fn trusted_sids<'a>(user: &'a str, expected: &'a str) -> Vec<&'a str> {
    let built = split(expected).map(|(_, entries)| entries).unwrap_or_default();
    let sids = built.into_iter().filter_map(|entry| entry.split(';').nth(5));
    TRUSTED.into_iter().chain([user]).chain(sids).collect()
}

/// Inherit-only (`IO`) entries count too; no list at all
/// (`NO_ACCESS_CONTROL`) lets everyone in.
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

/// To write is to add a file or folder, write attributes, delete, or change
/// the access list or the owner.
fn rights_write(rights: &str) -> bool {
    const WRITE: u32 =
        0x2 | 0x4 | 0x10 | 0x40 | 0x100 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000;
    let mask = match rights.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => token_mask(rights),
    };
    mask.is_none_or(|mask| mask & WRITE != 0)
}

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

/// `P` means nothing inherited. Both texts come from the system, so aliases
/// such as `LA` match.
pub fn is_owner_only_list(read: &str, expected: &str) -> bool {
    let (Some((flags, entries)), Some((_, allowed))) = (split(read), split(expected)) else {
        return false;
    };
    flags.contains('P') && !entries.is_empty() && entries.iter().all(|entry| allowed.contains(entry))
}

fn split(list: &str) -> Option<(&str, Vec<&str>)> {
    let body = list.strip_prefix("D:")?;
    let Some(at) = body.find('(') else {
        return Some((body, Vec::new()));
    };
    let (flags, entries) = body.split_at(at);
    let inner = entries.strip_prefix('(')?.strip_suffix(')')?;
    Some((flags, inner.split(")(").collect()))
}
