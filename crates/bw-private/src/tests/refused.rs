//! Refused: no owner, another user's link, and what cannot be read.

use super::*;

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

#[test]
fn a_link_with_no_owner_is_refused_as_a_volume_that_keeps_nothing() {
    let (_dir, path) = existing();
    let fake = Fake {
        link: Some(Owner::Missing),
        ..Fake::with(0o700)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
    assert_eq!(fake.reads.get(), 0, "followed a link with no owner");
}

#[test]
fn a_folder_others_could_write_in_is_refused_and_left_as_it_is() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o775);

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::OthersCanChange)), "{made:?}");
    assert_eq!(fake.repairs.get(), 0, "repaired a folder others could fill");
    assert_eq!(fake.mode.get(), 0o775);
}

#[test]
fn a_folder_whose_folders_above_others_could_change_is_refused() {
    let (_dir, path) = existing();
    let fake = Fake {
        is_safe_above: false,
        ..Fake::with(0o700)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::OthersCanChange)), "{made:?}");
    assert_eq!(fake.reads.get(), 0, "read a folder others could replace");
}

#[test]
fn nothing_is_made_under_a_folder_others_could_change() {
    let dir = tempfile::tempdir().expect("temp dir");
    let above = dir.path().join("above");
    let fake = Fake {
        is_safe_above: false,
        ..Fake::with(0)
    };

    let made = ensure_dir_with(&fake, &above.join("data"));

    assert!(matches!(made, Err(Refusal::OthersCanChange)), "{made:?}");
    assert!(!above.exists(), "made a folder under one others could change");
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
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    fn repair(&self, _: &Path, (): &()) -> io::Result<()> {
        Err(io::Error::other("not reached"))
    }

    fn strip_extended(&self, _: &Path) -> io::Result<()> {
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
