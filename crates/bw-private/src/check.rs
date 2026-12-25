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

/// A Unix folder above the data folder keeps it from others when the user
/// or root owns it (`is_trusted_owner`) and nobody else may write in it,
/// unless it is sticky, as `/tmp` is: there others may add their own
/// entries but not rename or remove another's.
pub fn is_safe_above(is_trusted_owner: bool, mode: u32) -> bool {
    const OTHERS_WRITE: u32 = 0o022;
    const STICKY: u32 = 0o1000;
    is_trusted_owner && (mode & OTHERS_WRITE == 0 || mode & STICKY != 0)
}

/// A Unix mode lets the group or others write.
pub fn lets_others_write_mode(mode: u32) -> bool {
    mode & 0o022 != 0
}

/// A Windows access list read back, as SDDL, lets someone write in the
/// folder, or in what it holds, who is not one of `trusted` (the user's
/// SID, and the system's own accounts such as `SY`): an allowing entry for
/// another SID, inherited only by what is in it (`IO`) or not, whose rights
/// hold any right to change it. Rights it cannot read are taken as a right
/// to write, and so is a list it cannot read.
pub fn lets_others_write_list(read: &str, trusted: &[&str]) -> bool {
    let Some((_, entries)) = split(read) else {
        return true;
    };
    entries.iter().any(|entry| {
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
