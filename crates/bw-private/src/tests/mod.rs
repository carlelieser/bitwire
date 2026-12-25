//! Fail closed, on every system: a thing whose protection cannot be had is
//! not made; a folder already there is repaired, left or refused; and what
//! does not read back private is refused. The fake keeps a folder's mode
//! in memory, so another owner, a failed repair and a volume that keeps no
//! modes can be had without them.

use std::cell::{Cell, RefCell};

use super::*;
use crate::acl::{PosixList, Removal, remove_posix_lists};

mod checked;
mod config;
#[cfg(target_os = "linux")]
mod linux;
mod made;
mod refused;
mod trusted;

/// A system that cannot build the protection, but would make the thing
/// with the access it inherits if asked.
struct Unprotectable;

impl Maker for Unprotectable {
    type Protection = ();

    fn protection(&self, object: Object) -> io::Result<()> {
        Err(io::Error::other(format!("no access list for a {object:?}")))
    }

    fn make_dir(&self, path: &Path, (): &()) -> io::Result<()> {
        std::fs::create_dir(path)
    }

    fn set_made(&self, _: &Path, (): &()) -> io::Result<()> {
        Err(io::Error::other("not reached"))
    }

    fn make_above(&self, _: &Path) -> io::Result<bool> {
        Err(io::Error::other("not reached"))
    }

    fn is_own_made(&self, _: &Path) -> io::Result<bool> {
        Err(io::Error::other("not reached"))
    }

    fn make_file(&self, path: &Path, (): &()) -> io::Result<File> {
        File::create_new(path)
    }

    fn folder(&self, _: &Path, (): &()) -> io::Result<Found> {
        Err(io::Error::other("not reached"))
    }

    fn link_owner(&self, _: &Path) -> io::Result<Option<Owner>> {
        Err(io::Error::other("not reached"))
    }

    fn is_trusted_link(&self, _: &Path) -> io::Result<bool> {
        Err(io::Error::other("not reached"))
    }

    fn is_safe_from(&self, _: &Path) -> io::Result<bool> {
        Err(io::Error::other("not reached"))
    }

    fn is_private_file(&self, _: &File, (): &()) -> io::Result<bool> {
        Err(io::Error::other("not reached"))
    }

    fn repair(&self, _: &Path, (): &()) -> io::Result<()> {
        Err(io::Error::other("not reached"))
    }

    fn strip_extended(&self, _: &Path) -> io::Result<()> {
        Err(io::Error::other("not reached"))
    }
}

/// One folder's owner and mode, kept here; the folder itself is real, so
/// it is there or not.
struct Fake {
    owner: Owner,
    /// Its owner, when not the user, is the system (root).
    is_system_owned: bool,
    /// The owner of the link the path ends in; none for no link.
    link: Option<Owner>,
    /// A link above the folder is another user's.
    is_foreign_above: bool,
    /// No folder above lets others replace it.
    is_safe_above: bool,
    mode: Cell<u32>,
    /// The volume keeps the modes it is given.
    keeps: bool,
    /// A folder missing above is made by another process as this one
    /// makes it.
    made_meanwhile: bool,
    /// Another user swaps a link in for each folder as soon as it is made.
    swapped: bool,
    /// How often a folder just made was given its full protection.
    given: Cell<u32>,
    repair_fails: bool,
    repairs: Cell<u32>,
    /// It has an extended access list, which makes it open to others.
    has_extended: Cell<bool>,
    /// The entries of that list, as the system reads them.
    list: RefCell<AccessList>,
    /// The list whose removal fails while it has one.
    failing_list: Option<PosixList>,
    /// The volume keeps access lists.
    keeps_lists: bool,
    /// The lists removed, in order.
    removed: RefCell<Vec<PosixList>>,
    /// The read of the folder that fails, counted from 1; none never.
    failing_read: Option<u32>,
    reads: Cell<u32>,
    /// Its group is the user's own private group, which may write.
    is_private_group: bool,
}

/// The user the fake's folders are of, and their group.
const ANA: u32 = 501;
const ANAS_GROUP: u32 = 501;
/// A group of many users, Ana's primary group when hers is not private.
const STAFF: u32 = 20;

impl Accounts for Fake {
    fn user(&self, _: u32) -> Option<Account> {
        let gid = if self.is_private_group { ANAS_GROUP } else { STAFF };
        Some(Account {
            name: "ana".to_owned(),
            gid,
        })
    }

    fn group(&self, _: u32) -> Option<Group> {
        Some(Group {
            name: "ana".to_owned(),
            members: Vec::new(),
        })
    }
}

impl Fake {
    /// A folder already at the path, with `mode`, of the user's.
    fn with(mode: u32) -> Self {
        Self {
            owner: Owner::User,
            is_system_owned: false,
            link: None,
            is_foreign_above: false,
            is_safe_above: true,
            mode: Cell::new(mode),
            keeps: true,
            made_meanwhile: false,
            swapped: false,
            given: Cell::new(0),
            repair_fails: false,
            repairs: Cell::new(0),
            has_extended: Cell::new(false),
            list: RefCell::new(AccessList::Absent),
            failing_list: None,
            keeps_lists: true,
            removed: RefCell::new(Vec::new()),
            failing_read: None,
            reads: Cell::new(0),
            is_private_group: false,
        }
    }
}

const FOLDER: u32 = 0o700;
/// What a volume that keeps no modes answers for everything.
const OPEN: u32 = 0o777;

impl Maker for Fake {
    type Protection = u32;

    fn protection(&self, _: Object) -> io::Result<u32> {
        Ok(FOLDER)
    }

    fn make_dir(&self, path: &Path, mode: &u32) -> io::Result<()> {
        std::fs::create_dir(path)?;
        self.mode.set(if self.keeps { *mode } else { OPEN });
        Ok(())
    }

    fn set_made(&self, _: &Path, _: &u32) -> io::Result<()> {
        self.given.set(self.given.get() + 1);
        Ok(())
    }

    /// Read back as the volume keeps it.
    fn make_above(&self, path: &Path) -> io::Result<bool> {
        std::fs::create_dir(path)?;
        if self.made_meanwhile {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        Ok(self.keeps)
    }

    fn is_own_made(&self, _: &Path) -> io::Result<bool> {
        Ok(!self.swapped)
    }

    fn make_file(&self, path: &Path, _: &u32) -> io::Result<File> {
        File::create_new(path)
    }

    fn folder(&self, _: &Path, mode: &u32) -> io::Result<Found> {
        self.reads.set(self.reads.get() + 1);
        if self.failing_read == Some(self.reads.get()) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let folder = UnixFolder {
            uid: ANA,
            gid: ANAS_GROUP,
            mode: self.mode.get(),
            has_extended_acl: self.has_extended.get(),
        };
        Ok(Found {
            owner: self.owner,
            is_private: !folder.has_extended_acl && is_owner_only_mode(folder.mode, *mode),
            others_can_write: lets_others_write_own(folder, ANA, self),
        })
    }

    fn link_owner(&self, _: &Path) -> io::Result<Option<Owner>> {
        Ok(self.link)
    }

    fn is_trusted_link(&self, _: &Path) -> io::Result<bool> {
        Ok(!self.is_foreign_above)
    }

    fn is_safe_from(&self, _: &Path) -> io::Result<bool> {
        Ok(self.is_safe_above)
    }

    fn is_private_file(&self, _: &File, _: &u32) -> io::Result<bool> {
        Ok(self.keeps)
    }

    fn repair(&self, _: &Path, mode: &u32) -> io::Result<()> {
        self.repairs.set(self.repairs.get() + 1);
        if self.repair_fails {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        if self.keeps {
            self.mode.set(self.mode.get() & mode);
        }
        Ok(())
    }

    /// Removes its lists as Linux does, one by one.
    fn strip_extended(&self, _: &Path) -> io::Result<()> {
        remove_posix_lists(|list| self.remove_list(list))?;
        self.has_extended.set(false);
        self.list.replace(AccessList::Absent);
        Ok(())
    }
}

impl crate::config::ListedWriters for Fake {
    fn lets_others_write_by_list(&self, _: &Path) -> bool {
        list_lets_others_write(&self.list.borrow(), ANA, self)
    }
}

impl crate::config::SystemOwners for Fake {
    fn is_system_owned(&self, _: &Path) -> io::Result<bool> {
        Ok(self.is_system_owned)
    }
}

impl Fake {
    fn remove_list(&self, list: PosixList) -> Removal {
        if !self.keeps_lists {
            return Removal::Unkept;
        }
        if self.failing_list == Some(list) && self.has_extended.get() {
            return Removal::Failed(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        self.removed.borrow_mut().push(list);
        Removal::Removed
    }
}

fn existing() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    std::fs::create_dir(&path).expect("the folder already there");
    (dir, path)
}
