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
