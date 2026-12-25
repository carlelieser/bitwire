//! An extended access list on the data folder, and the settings file
//! (A-167), on every system through the fake. A client's walk is the
//! checked folder's (`checked.rs`).

use super::*;
use crate::config::{ConfigFolder, ConfigPart, ConfigState, ensure_config_with};

fn listed(mode: u32) -> Fake {
    let fake = Fake::with(mode);
    fake.has_extended.set(true);
    fake
}

#[test]
fn a_data_folder_with_an_extended_access_list_has_it_removed_and_starts() {
    let (_dir, path) = existing();
    let fake = listed(0o700);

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
    assert!(!fake.has_extended.get(), "the list is still there");
}

#[test]
fn an_extended_access_list_that_cannot_be_removed_is_refused_as_unkept() {
    let (_dir, path) = existing();
    let fake = Fake {
        failing_list: Some(PosixList::Access),
        ..listed(0o700)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
}

#[test]
fn a_folder_made_with_a_list_from_the_folder_above_has_it_removed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fake = listed(0o700);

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
    assert!(!fake.has_extended.get());
}

/// A default list would pass its entries to everything made in the folder
/// (#586).
#[test]
fn a_data_folder_with_a_default_list_has_it_removed_with_its_access_list() {
    let (_dir, path) = existing();
    let fake = listed(0o700);

    let made = ensure_dir_with(&fake, &path).map(|ensured| ensured.folder);

    assert!(matches!(made, Ok(Folder::Repaired)), "{made:?}");
    assert_eq!(*fake.removed.borrow(), [PosixList::Access, PosixList::Default]);
}

#[test]
fn a_default_list_that_cannot_be_removed_is_refused_as_unkept() {
    let (_dir, path) = existing();
    let fake = Fake {
        failing_list: Some(PosixList::Default),
        ..listed(0o700)
    };

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
}

#[test]
fn a_volume_that_keeps_no_lists_passes_the_removal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (_existing, open) = existing();
    let unkept = || Fake {
        keeps_lists: false,
        ..Fake::with(0o755)
    };

    let made = ensure_dir_with(&unkept(), &dir.path().join("data")).map(|ensured| ensured.folder);
    let repaired = ensure_dir_with(&unkept(), &open).map(|ensured| ensured.folder);

    assert!(matches!(made, Ok(Folder::Made)), "{made:?}");
    assert!(matches!(repaired, Ok(Folder::Repaired)), "{repaired:?}");
}

/// A `0770` data folder of the user's own private group, which may write.
fn private_group(fake: Fake) -> Fake {
    Fake {
        is_private_group: true,
        ..fake
    }
}

/// A list on the data folder is Bitwire's to remove: it never makes the
/// folder others' (#594), and the repair goes all the way to `0700`.
#[test]
fn a_private_group_data_folder_with_a_list_is_repaired_to_0700_with_no_lists_and_starts() {
    let (_dir, path) = existing();
    let fake = private_group(listed(0o770));

    let made = ensure_dir_with(&fake, &path).map(|ensured| ensured.folder);

    assert!(matches!(made, Ok(Folder::Repaired)), "{made:?}");
    assert_eq!(fake.mode.get(), 0o700);
    assert!(!fake.has_extended.get(), "the list is still there");
    assert_eq!(*fake.removed.borrow(), [PosixList::Access, PosixList::Default]);
}

#[test]
fn a_private_group_data_folder_with_no_list_starts_owner_only() {
    let (_dir, path) = existing();
    let fake = private_group(Fake::with(0o770));

    let made = ensure_dir_with(&fake, &path).map(|ensured| ensured.folder);

    assert!(matches!(made, Ok(Folder::Repaired)), "{made:?}");
    assert_eq!(fake.mode.get(), 0o700);
}

#[test]
fn a_list_that_cannot_be_removed_from_a_private_group_data_folder_is_refused_as_unkept() {
    let (_dir, path) = existing();
    let fake = private_group(Fake {
        failing_list: Some(PosixList::Access),
        ..listed(0o770)
    });

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
}

/// Its volume keeps no modes: the repair leaves it `0770`.
#[test]
fn a_private_group_data_folder_still_open_after_its_repair_is_refused_as_unkept() {
    let (_dir, path) = existing();
    let fake = private_group(Fake {
        keeps: false,
        ..listed(0o770)
    });

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::NotKept)), "{made:?}");
    assert_eq!(fake.repairs.get(), 1);
}

#[test]
fn a_data_folder_another_group_may_write_in_is_refused_with_its_list_and_left() {
    let (_dir, path) = existing();
    let fake = listed(0o770);

    let made = ensure_dir_with(&fake, &path);

    assert!(matches!(made, Err(Refusal::OthersCanChange)), "{made:?}");
    assert_eq!(fake.repairs.get(), 0);
    assert!(fake.has_extended.get(), "its list was removed");
}

/// A client's check gives the engine's outcome, and changes nothing.
#[test]
fn the_check_passes_a_private_group_data_folder_with_a_list_and_leaves_it() {
    let (_dir, path) = existing();
    let fake = private_group(listed(0o770));

    let checked = crate::checked::check_dir_with(&fake, &path);

    assert!(checked.is_ok(), "{checked:?}");
    assert_eq!(fake.mode.get(), 0o770);
    assert!(fake.has_extended.get(), "the check removed the list");
}

fn config_file() -> (tempfile::TempDir, std::path::PathBuf) {
    let (dir, folder) = existing();
    let file = folder.join("config.toml");
    std::fs::write(&file, "").expect("a settings file");
    (dir, file)
}

#[test]
fn a_settings_file_others_may_read_that_cannot_be_made_private_is_read_with_a_warning() {
    let (_dir, file) = config_file();
    let fake = Fake {
        repair_fails: true,
        ..Fake::with(0o644)
    };

    let state = ensure_config_with(&fake, &file, ConfigFolder::Shared);

    assert_eq!(state, Ok(ConfigState::NotPrivate));
}

#[test]
fn a_settings_file_others_may_change_refuses_by_the_part_they_may() {
    let (_dir, file) = config_file();

    let shared = ensure_config_with(&Fake::with(0o666), &file, ConfigFolder::Shared);
    let own = ensure_config_with(&Fake::with(0o777), &file, ConfigFolder::Own);

    assert_eq!(shared, Err(ConfigPart::File));
    assert_eq!(own, Err(ConfigPart::Folder));
}

#[test]
fn no_settings_file_is_neither_read_nor_checked() {
    let (_dir, folder) = existing();
    let fake = Fake::with(0o777);

    let state = ensure_config_with(&fake, &folder.join("config.toml"), ConfigFolder::Own);

    assert_eq!(state, Ok(ConfigState::Absent));
    assert_eq!(fake.reads.get(), 0);
}
