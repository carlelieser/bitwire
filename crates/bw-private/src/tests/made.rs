//! What is made, repaired or left, and what the volume does not keep.

use super::*;

#[test]
fn a_folder_whose_protection_fails_is_not_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    let ensured = ensure_dir_with(&Unprotectable, &path);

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
        ..Fake::with(0o755)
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

/// Its volume keeps no modes: refused as one that keeps nothing (82), not
/// as a folder that could not be made, and nothing more is made in it.
#[test]
fn a_folder_made_above_that_reads_back_open_is_refused_as_unkept() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("above").join("data");
    let fake = Fake {
        keeps: false,
        ..Fake::with(0)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
    assert!(!path.exists(), "the data folder was made under it");
}

/// Another process made a folder missing above as this one did: the
/// folder is made in it, and the walk after it checks what that one is.
#[test]
fn a_folder_above_made_meanwhile_is_made_in() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("above").join("data");
    let fake = Fake {
        made_meanwhile: true,
        ..Fake::with(0)
    };

    let made = ensure_dir_with(&fake, &path);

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
