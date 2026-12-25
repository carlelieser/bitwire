//! The check a process runs before it writes in a data folder it did not
//! make: nothing is made or repaired, and only a folder of the user's that
//! nobody else may write in, under folders nobody else can change, passes.
//! And a link of another user's anywhere on the path is refused (A-160 Q5).

use super::*;
use crate::checked::check_dir_with;

#[test]
fn a_link_of_another_users_above_the_folder_is_refused_and_nothing_is_made() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    let fake = Fake {
        is_foreign_above: true,
        ..Fake::with(0o700)
    };

    let made = ensure_dir_with(&fake, &path);

    let link = dir.path();
    assert!(
        matches!(&made, Err(Refusal::ForeignLinkAbove { link: at, depth: 1 }) if at == link),
        "{made:?}"
    );
    assert!(!path.exists(), "made under another user's link");
}

/// The link above is named, and its depth gives it back from the folder's
/// path (P-134); the folder itself, or the link its path ends in, is not
/// (P-83), below.
#[test]
fn the_check_refuses_a_link_of_another_users_above_the_folder_naming_it() {
    let (dir, path) = existing();
    let fake = Fake {
        is_foreign_above: true,
        ..Fake::with(0o700)
    };

    let checked = check_dir_with(&fake, &path);

    let Err(Refusal::ForeignLinkAbove { link, depth }) = &checked else {
        panic!("{checked:?}");
    };
    assert_eq!(link, dir.path());
    assert_eq!(
        path.ancestors().nth(*depth),
        Some(dir.path()),
        "rebuilt from the folder"
    );
}

/// After each folder is made it is read again, as itself: a link swapped
/// in for it is refused before the folder is given anything or anything is
/// made in it (A-160 Q5).
#[test]
fn a_link_swapped_in_for_a_folder_just_made_is_refused_before_any_write() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    let deeper = dir.path().join("above").join("data");
    let fake = Fake {
        swapped: true,
        ..Fake::with(0o700)
    };

    let itself = ensure_dir_with(&fake, &path);
    let above = ensure_dir_with(&fake, &deeper);

    assert!(matches!(itself, Err(Refusal::ForeignOwner)), "{itself:?}");
    assert!(matches!(above, Err(Refusal::ForeignOwner)), "{above:?}");
    assert_eq!(fake.given.get(), 0, "gave its protection through the link");
    assert!(!deeper.exists(), "made in what was swapped in");
}

#[test]
fn the_check_makes_no_folder_that_is_missing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    let checked = check_dir_with(&Fake::with(0o700), &path);

    assert!(checked.is_err(), "{checked:?}");
    assert!(!path.exists(), "the check made the folder");
}

#[test]
fn the_check_refuses_a_folder_others_can_write_in() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o777);

    let checked = check_dir_with(&fake, &path);

    assert!(matches!(checked, Err(Refusal::OthersCanChange)), "{checked:?}");
}

/// Nobody else can put anything in it, so it may be read; making it
/// owner-only is the engine's start's to do, and until then nothing is
/// written in it (#553).
#[test]
fn the_check_passes_a_folder_others_can_only_read_to_be_read_and_repairs_nothing() {
    let (_dir, path) = existing();
    let fake = Fake::with(0o755);

    let checked = check_dir_with(&fake, &path);

    let resolved = std::fs::canonicalize(&path).expect("the real path");
    assert_eq!(checked.ok(), Some((resolved, Accepted::ToRepair)));
    assert_eq!(fake.repairs.get(), 0, "the check repaired the folder");
}

#[test]
fn the_check_refuses_a_folder_under_one_others_can_change() {
    let (_dir, path) = existing();
    let fake = Fake {
        is_safe_above: false,
        ..Fake::with(0o700)
    };

    let checked = check_dir_with(&fake, &path);

    assert!(matches!(checked, Err(Refusal::OthersCanChange)), "{checked:?}");
}

#[test]
fn the_check_refuses_another_users_folder_and_another_users_link() {
    let (_dir, path) = existing();
    let theirs = Fake {
        owner: Owner::Other,
        ..Fake::with(0o700)
    };
    let their_link = Fake {
        link: Some(Owner::Other),
        ..Fake::with(0o700)
    };

    let of_folder = check_dir_with(&theirs, &path);
    let of_link = check_dir_with(&their_link, &path);

    assert!(matches!(of_folder, Err(Refusal::ForeignOwner)), "{of_folder:?}");
    assert!(matches!(of_link, Err(Refusal::ForeignOwner)), "{of_link:?}");
    assert_eq!(their_link.reads.get(), 0, "followed another user's link");
}

#[test]
fn the_check_passes_an_owner_only_folder_by_its_resolved_path() {
    let (_dir, path) = existing();

    let checked = check_dir_with(&Fake::with(0o700), &path);

    let resolved = std::fs::canonicalize(&path).expect("the real path");
    assert_eq!(checked.ok(), Some((resolved, Accepted::Kept)));
}
