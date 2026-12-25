//! An extended access list on the data folder, a client's walk, and the
//! settings file (A-167), on every system through the fake.

use super::*;
use crate::client::check_dir_with;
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

    assert!(matches!(made, Ok(Ensured { folder: Folder::Repaired, .. })), "{made:?}");
    assert!(!fake.has_extended.get(), "the list is still there");
}

#[test]
fn an_extended_access_list_that_cannot_be_removed_is_refused_as_unkept() {
    let (_dir, path) = existing();
    let fake = Fake {
        strip_fails: true,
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

    assert!(matches!(made, Ok(Ensured { folder: Folder::Made, .. })), "{made:?}");
    assert!(!fake.has_extended.get());
}

#[test]
fn a_clients_walk_changes_nothing_and_refuses_as_the_engine_does() {
    let (_dir, path) = existing();
    let readable = Fake::with(0o755);
    let foreign = Fake {
        owner: Owner::Other,
        ..Fake::with(0o700)
    };
    let changeable = Fake::with(0o777);
    let unsafe_above = Fake {
        is_safe_above: false,
        ..Fake::with(0o700)
    };

    assert!(matches!(check_dir_with(&readable, &path), Ok(Some(_))));
    assert_eq!((readable.repairs.get(), readable.mode.get()), (0, 0o755));
    assert!(matches!(check_dir_with(&foreign, &path), Err(Refusal::ForeignOwner)));
    assert!(matches!(check_dir_with(&changeable, &path), Err(Refusal::OthersCanChange)));
    assert!(matches!(check_dir_with(&unsafe_above, &path), Err(Refusal::OthersCanChange)));
}

#[test]
fn a_clients_walk_of_a_folder_not_there_reads_nothing_and_makes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");

    let checked = check_dir_with(&Fake::with(0o700), &path);

    assert!(matches!(checked, Ok(None)), "{checked:?}");
    assert!(!path.exists());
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
