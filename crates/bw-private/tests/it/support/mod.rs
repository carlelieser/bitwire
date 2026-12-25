//! What the pure tests share: an account database each test sets, a Unix
//! folder by its facts, and a POSIX access list as its bytes.

use bw_private::{Account, Accounts, Group, UnixFolder};

pub const ME: u32 = 1000;
pub const MY_GROUP: u32 = 1000;

/// The account database, the same for every id asked, so each test changes
/// one fact; none for a lookup that fails.
pub struct Book {
    pub user: Option<Account>,
    pub group: Option<Group>,
}

impl Accounts for Book {
    fn user(&self, _: u32) -> Option<Account> {
        self.user.clone()
    }

    fn group(&self, _: u32) -> Option<Group> {
        self.group.clone()
    }
}

/// The user `ana`, whose primary group is `ana`, of no other member.
pub fn private() -> Book {
    Book {
        user: Some(Account {
            name: "ana".to_owned(),
            gid: MY_GROUP,
        }),
        group: Some(group("ana", &[])),
    }
}

pub fn group(name: &str, members: &[&str]) -> Group {
    Group {
        name: name.to_owned(),
        members: members.iter().map(|member| (*member).to_owned()).collect(),
    }
}

pub fn folder(uid: u32, gid: u32, mode: u32) -> UnixFolder {
    UnixFolder {
        uid,
        gid,
        mode,
        has_extended_acl: false,
    }
}

/// A POSIX entry's id where it names no one.
pub const NO_ID: u32 = u32::MAX;
/// The mode's own three entries: the owner, the group, others.
pub const BASE: [(u16, u16, u32); 3] = [(0x01, 7, NO_ID), (0x04, 5, NO_ID), (0x20, 0, NO_ID)];

/// The version, then tag, rights and id of each entry, little-endian.
pub fn posix(entries: &[(u16, u16, u32)]) -> Vec<u8> {
    let mut bytes = 2_u32.to_le_bytes().to_vec();
    for (tag, perm, id) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(perm.to_le_bytes());
        bytes.extend(id.to_le_bytes());
    }
    bytes
}
