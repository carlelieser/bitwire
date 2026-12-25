//! The access an owner-only thing is made with on Windows, as data: the
//! user and SYSTEM with full access, nothing inherited from the folder
//! above. Pure, so it is tested on every system.

/// A security identifier in its string form, `S-1-5-21-…`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserSid(String);

impl UserSid {
    /// Only `S-` and numbers joined by `-`, so it can stand in an access
    /// list's text as is.
    pub fn parse(text: &str) -> Option<Self> {
        let numbers = text.strip_prefix("S-")?;
        let is_numbers = numbers
            .split('-')
            .all(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()));
        is_numbers.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trustee {
    User(UserSid),
    /// `S-1-5-18`, which backs up and indexes the user's files.
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Full,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub trustee: Trustee,
    pub access: Access,
}

/// An access list that allows its entries and nothing else. A protected
/// list takes no entry from the folder above.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnerOnly {
    /// The user, even when Bitwire runs elevated (the system would otherwise
    /// give the object to Administrators). A pipe keeps the system's owner (#288).
    pub owner: UserSid,
    pub is_protected: bool,
    pub entries: [Entry; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    /// Its entries pass to what is later made in it.
    Folder,
    File,
    Pipe,
}

pub fn owner_only_entries(user: &UserSid) -> OwnerOnly {
    OwnerOnly {
        owner: user.clone(),
        is_protected: true,
        entries: [
            Entry {
                trustee: Trustee::User(user.clone()),
                access: Access::Full,
            },
            Entry {
                trustee: Trustee::System,
                access: Access::Full,
            },
        ],
    }
}

impl OwnerOnly {
    /// The descriptor as SDDL, the text Windows builds one from: `O:` the
    /// owner of a folder or file, `P` protects the list, and on a folder
    /// `OICI` passes each entry to the files and folders made in it.
    pub fn sddl(&self, object: Object) -> String {
        let protection = if self.is_protected { "P" } else { "" };
        let inheritance = match object {
            Object::Folder => "OICI",
            Object::File | Object::Pipe => "",
        };
        let entries: String = self
            .entries
            .iter()
            .map(|entry| {
                format!(
                    "(A;{inheritance};{};;;{})",
                    rights(entry.access),
                    trustee(&entry.trustee)
                )
            })
            .collect();
        let owner = match object {
            Object::Folder | Object::File => format!("O:{}", self.owner.as_str()),
            Object::Pipe => String::new(),
        };
        format!("{owner}D:{protection}{entries}")
    }
}

fn rights(access: Access) -> &'static str {
    match access {
        Access::Full => "FA",
    }
}

fn trustee(trustee: &Trustee) -> &str {
    match trustee {
        Trustee::User(sid) => sid.as_str(),
        Trustee::System => "SY",
    }
}
