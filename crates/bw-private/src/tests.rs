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
    is_own: bool,
    mode: Cell<u32>,
    /// The volume keeps the modes it is given.
    keeps: bool,
    repair_fails: bool,
    repairs: Cell<u32>,
}

impl Fake {
    /// A folder already at the path, with `mode`, of the user's.
    fn with(mode: u32) -> Self {
        Self {
            is_own: true,
            mode: Cell::new(mode),
            keeps: true,
            repair_fails: false,
            repairs: Cell::new(0),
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
        Ok(Found {
            is_own: self.is_own,
            is_private: is_owner_only_mode(self.mode.get(), *mode),
        })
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

    assert!(matches!(made, Ok(Folder::Made)), "{made:?}");
    assert_eq!(fake.mode.get(), 0o700);
}

#[test]
fn the_users_open_folder_is_made_owner_only() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o755);

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Ok(Folder::Repaired)), "{made:?}");
    assert_eq!(fake.mode.get(), 0o700);
}

#[test]
fn an_owner_only_folder_is_left_as_it_is() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o700);

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Ok(Folder::Kept)), "{made:?}");
    assert_eq!(fake.repairs.get(), 0, "repaired a private folder");
}

#[test]
fn a_tighter_folder_is_not_loosened() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o500);

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Ok(Folder::Kept)), "{made:?}");
    assert_eq!(fake.mode.get(), 0o500);
}

#[test]
fn another_users_folder_is_refused_and_left_as_it_is() {
    let (_dir, path) = existing();
    let fake = Fake {
        is_own: false,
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
