//! Fail closed, on every system: a thing whose protection cannot be had is
//! not made; a folder already there is repaired, left or refused; and what
//! does not read back private is refused. The fake keeps a folder's mode
//! in memory, so another owner, a failed repair and a volume that keeps no
//! modes can be had without them.

use std::cell::Cell;

use super::*;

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

    fn make_file(&self, path: &Path, (): &()) -> io::Result<File> {
        File::create_new(path)
    }

    fn folder(&self, _: &Path, (): &()) -> io::Result<Found> {
        Err(io::Error::other("not reached"))
    }

    fn link_owner(&self, _: &Path) -> io::Result<Option<Owner>> {
        Err(io::Error::other("not reached"))
    }

    fn is_private_file(&self, _: &File, (): &()) -> io::Result<bool> {
        Err(io::Error::other("not reached"))
    }

    fn repair(&self, _: &Path, (): &()) -> io::Result<()> {
        Err(io::Error::other("not reached"))
    }
}

/// One folder's owner and mode, kept here; the folder itself is real, so
/// it is there or not.
struct Fake {
    owner: Owner,
    /// The owner of the link the path ends in; none for no link.
    link: Option<Owner>,
    mode: Cell<u32>,
    /// The volume keeps the modes it is given.
    keeps: bool,
    repair_fails: bool,
    repairs: Cell<u32>,
    /// The read of the folder that fails, counted from 1; none never.
    failing_read: Option<u32>,
    reads: Cell<u32>,
}

impl Fake {
    /// A folder already at the path, with `mode`, of the user's.
    fn with(mode: u32) -> Self {
        Self {
            owner: Owner::User,
            link: None,
            mode: Cell::new(mode),
            keeps: true,
            repair_fails: false,
            repairs: Cell::new(0),
            failing_read: None,
            reads: Cell::new(0),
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

    fn make_file(&self, path: &Path, _: &u32) -> io::Result<File> {
        File::create_new(path)
    }

    fn folder(&self, _: &Path, mode: &u32) -> io::Result<Found> {
        self.reads.set(self.reads.get() + 1);
        if self.failing_read == Some(self.reads.get()) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(Found {
            owner: self.owner,
            is_private: is_owner_only_mode(self.mode.get(), *mode),
        })
    }

    fn link_owner(&self, _: &Path) -> io::Result<Option<Owner>> {
        Ok(self.link)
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
}

fn existing() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    std::fs::create_dir(&path).expect("the folder already there");
    (dir, path)
}

#[test]
fn a_folder_whose_protection_fails_is_not_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    let made = create_dir_with(&Unprotectable, &path);
    let ensured = ensure_dir_with(&Unprotectable, &path);

    assert!(made.is_err(), "made without its protection");
    assert!(matches!(ensured, Err(Refusal::NotMade(_))), "{ensured:?}");
    assert!(!path.exists(), "a folder was made with inherited access");
}

#[test]
fn a_file_whose_protection_fails_is_not_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");

    let made = create_file_with(&Unprotectable, &path);

    assert!(made.is_err(), "made without its protection");
    assert!(!path.exists(), "a file was made with inherited access");
}

#[test]
fn a_new_folder_is_made_owner_only() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fake = Fake::with(0);

    let made = ensure_dir_with(&fake, &dir.path().join("data"));

    assert!(
        matches!(
            made,
            Ok(Ensured {
                folder: Folder::Made,
                ..
            })
        ),
        "{made:?}"
    );
    assert_eq!(fake.mode.get(), 0o700);
}

#[test]
fn the_users_open_folder_is_made_owner_only() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o755);

    let made = ensure_dir_with(&fake, &path);

    assert!(
        matches!(
            made,
            Ok(Ensured {
                folder: Folder::Repaired,
                ..
            })
        ),
        "{made:?}"
    );
    assert_eq!(fake.mode.get(), 0o700);
}

#[test]
fn an_owner_only_folder_is_left_as_it_is() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o700);

    let made = ensure_dir_with(&fake, &path);

    assert!(
        matches!(
            made,
            Ok(Ensured {
                folder: Folder::Kept,
                ..
            })
        ),
        "{made:?}"
    );
    assert_eq!(fake.repairs.get(), 0, "repaired a private folder");
}

#[test]
fn a_tighter_folder_is_not_loosened() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o500);

    let made = ensure_dir_with(&fake, &path);

    assert!(
        matches!(
            made,
            Ok(Ensured {
                folder: Folder::Kept,
                ..
            })
        ),
        "{made:?}"
    );
    assert_eq!(fake.mode.get(), 0o500);
}

#[test]
fn another_users_folder_is_refused_and_left_as_it_is() {
    let (_dir, path) = existing();
    let fake = Fake {
        owner: Owner::Other,
        ..Fake::with(0o755)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::ForeignOwner)), "{made:?}");
    assert_eq!(fake.repairs.get(), 0, "changed another user's folder");
    assert_eq!(fake.mode.get(), 0o755);
}

#[test]
fn a_repair_that_fails_is_refused() {
    let (_dir, path) = existing();
    let fake = Fake {
        repair_fails: true,
        ..Fake::with(0o755)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotPrivate(_))), "{made:?}");
}

#[test]
fn a_repair_the_volume_does_not_keep_is_refused() {
    let (_dir, path) = existing();
    let fake = Fake {
        keeps: false,
        ..Fake::with(OPEN)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
    assert_eq!(fake.repairs.get(), 1);
}

#[test]
fn a_new_folder_the_volume_does_not_keep_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fake = Fake {
        keeps: false,
        ..Fake::with(0)
    };

    let made = ensure_dir_with(&fake, &dir.path().join("data"));

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
}

#[test]
fn a_file_the_volume_does_not_keep_is_refused_and_removed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");
    let fake = Fake {
        keeps: false,
        ..Fake::with(0)
    };

    let made = create_file_with(&fake, &path);

    assert_eq!(
        made.map(drop).map_err(|error| error.kind()),
        Err(io::ErrorKind::PermissionDenied)
    );
    assert!(!path.exists(), "left a file open to others");
}

#[test]
fn a_folder_with_no_owner_is_refused_and_left_as_it_is() {
    let (_dir, path) = existing();
    let fake = Fake {
        owner: Owner::Missing,
        ..Fake::with(0o755)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
    assert_eq!(fake.repairs.get(), 0, "changed a folder with no owner");
}

#[test]
fn a_link_of_another_users_is_refused_whatever_it_names() {
    let (_dir, path) = existing();
    let fake = Fake {
        link: Some(Owner::Other),
        ..Fake::with(0o700)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::ForeignOwner)), "{made:?}");
    assert_eq!(fake.reads.get(), 0, "followed another user's link");
}

#[test]
fn a_link_of_the_users_is_followed() {
    let (_dir, path) = existing();
    let fake = Fake {
        link: Some(Owner::User),
        ..Fake::with(0o700)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(
        matches!(
            made,
            Ok(Ensured {
                folder: Folder::Kept,
                ..
            })
        ),
        "{made:?}"
    );
}

#[test]
fn a_folder_that_cannot_be_read_is_refused_and_left_as_it_is() {
    let (_dir, path) = existing();
    let fake = Fake {
        failing_read: Some(1),
        ..Fake::with(0o755)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotPrivate(_))), "{made:?}");
    assert_eq!(fake.repairs.get(), 0, "repaired a folder it could not read");
}

#[test]
fn a_repaired_folder_that_cannot_be_read_back_is_refused() {
    let (_dir, path) = existing();
    let fake = Fake {
        failing_read: Some(2),
        ..Fake::with(0o755)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotPrivate(_))), "{made:?}");
    assert_eq!(fake.repairs.get(), 1);
}

/// A file whose read-back fails, as on a volume with no access lists.
struct Unreadable;

impl Maker for Unreadable {
    type Protection = ();

    fn protection(&self, _: Object) -> io::Result<()> {
        Ok(())
    }

    fn make_dir(&self, _: &Path, (): &()) -> io::Result<()> {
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

    fn is_private_file(&self, _: &File, (): &()) -> io::Result<bool> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    fn repair(&self, _: &Path, (): &()) -> io::Result<()> {
        Err(io::Error::other("not reached"))
    }
}

#[test]
fn a_file_that_cannot_be_read_back_is_refused_and_removed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("rpc.token");

    let made = create_file_with(&Unreadable, &path);

    assert_eq!(
        made.map(drop).map_err(|error| error.kind()),
        Err(io::ErrorKind::Unsupported)
    );
    assert!(!path.exists(), "left the file it could not read back");
}
