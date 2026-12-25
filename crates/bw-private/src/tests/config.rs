//! The settings file, `config.toml`, and Bitwire's own folder for it
//! (A-167), on every system through the fake.

use super::*;
use crate::config::{ConfigFolder, ConfigPart, ConfigState, ensure_config_with};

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

    assert_eq!(
        state,
        Ok(ConfigState::NotPrivate {
            reason: Some("permission denied".to_owned())
        })
    );
}

/// P-139: with no reason from the system, as when what it read back was
/// still open, the warning has none.
#[test]
fn a_settings_file_still_open_once_repaired_is_read_with_a_warning_and_no_reason() {
    let (_dir, file) = config_file();
    let fake = Fake {
        keeps: false,
        ..Fake::with(0o644)
    };

    let state = ensure_config_with(&fake, &file, ConfigFolder::Shared);

    assert_eq!(state, Ok(ConfigState::NotPrivate { reason: None }));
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

/// Another account's settings file at `mode`: the system's (root, or
/// SYSTEM or Administrators) when `is_system_owned`.
fn owned_by_another(mode: u32, is_system_owned: bool) -> Fake {
    Fake {
        owner: Owner::Other,
        is_system_owned,
        ..Fake::with(mode)
    }
}

/// The system's file, as the folder walk trusts it (#591): read as it is,
/// with a warning when others may read it, and never repaired.
#[test]
fn a_settings_file_the_system_owns_is_read_as_it_is_and_never_repaired() {
    let (_dir, file) = config_file();
    let readable = owned_by_another(0o644, true);
    let private = owned_by_another(0o600, true);

    let warned = ensure_config_with(&readable, &file, ConfigFolder::Shared);
    let kept = ensure_config_with(&private, &file, ConfigFolder::Shared);

    assert_eq!(warned, Ok(ConfigState::NotPrivate { reason: None }));
    assert_eq!(kept, Ok(ConfigState::Private));
    assert_eq!((readable.repairs.get(), private.repairs.get()), (0, 0));
}

#[test]
fn a_settings_file_others_may_change_or_another_user_owns_is_refused() {
    let (_dir, file) = config_file();

    let writable = ensure_config_with(&owned_by_another(0o666, true), &file, ConfigFolder::Shared);
    let theirs = ensure_config_with(&owned_by_another(0o644, false), &file, ConfigFolder::Shared);

    assert_eq!((writable, theirs), (Err(ConfigPart::File), Err(ConfigPart::File)));
}

const NO_ID: u32 = u32::MAX;
const USER: u16 = 0x02;
const GROUP: u16 = 0x08;
const MASK: u16 = 0x10;
const MALLORY: u32 = 1001;
/// A group that is no primary group of the user's.
const DEVELOPERS: u32 = 30;
const READ: u16 = 0o4;
const READ_WRITE: u16 = 0o6;

/// A `system.posix_acl_access` value: the mode's three entries, `named`,
/// and a mask of all.
fn posix_list(named: (u16, u16, u32)) -> AccessList {
    let entries = [
        (0x01, 7, NO_ID),
        named,
        (0x04, 0, NO_ID),
        (MASK, 7, NO_ID),
        (0x20, 0, NO_ID),
    ];
    let mut bytes = 2_u32.to_le_bytes().to_vec();
    for (tag, perm, id) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(perm.to_le_bytes());
        bytes.extend(id.to_le_bytes());
    }
    AccessList::Posix(bytes)
}

/// The user's thing at `mode`, with the access list `list`.
fn with_list(mode: u32, list: AccessList) -> Fake {
    let fake = Fake::with(mode);
    fake.has_extended.set(true);
    fake.list.replace(list);
    fake
}

/// Refused by `part`, and nothing changed: no repair, no list removed.
fn assert_refused(fake: &Fake, folder: ConfigFolder, part: ConfigPart) {
    let (_dir, file) = config_file();
    let mode = fake.mode.get();

    let state = ensure_config_with(fake, &file, folder);

    assert_eq!(state, Err(part));
    assert_eq!((fake.repairs.get(), fake.mode.get()), (0, mode));
    assert!(fake.has_extended.get(), "the list was removed");
    assert!(fake.removed.borrow().is_empty(), "a list was removed");
}

/// Repaired, owner-only, with no list left.
fn assert_repaired(fake: &Fake, folder: ConfigFolder) {
    let (_dir, file) = config_file();

    let state = ensure_config_with(fake, &file, folder);

    assert_eq!(state, Ok(ConfigState::Private));
    assert_eq!(fake.mode.get(), 0o700);
    assert!(!fake.has_extended.get(), "the list is still there");
    assert_eq!(*fake.list.borrow(), AccessList::Absent);
}

#[test]
fn a_settings_file_with_a_list_others_may_only_read_by_is_repaired_and_read() {
    assert_repaired(
        &with_list(0o700, posix_list((USER, READ, MALLORY))),
        ConfigFolder::Shared,
    );
    assert_repaired(
        &with_list(0o700, posix_list((GROUP, READ, DEVELOPERS))),
        ConfigFolder::Own,
    );
}

#[test]
fn a_settings_file_with_only_a_default_list_is_repaired_and_read() {
    assert_repaired(&with_list(0o700, AccessList::Absent), ConfigFolder::Own);
}

#[test]
fn a_settings_file_with_a_named_user_who_may_write_is_refused_and_left() {
    let fake = with_list(0o700, posix_list((USER, READ_WRITE, MALLORY)));

    assert_refused(&fake, ConfigFolder::Shared, ConfigPart::File);
}

#[test]
fn a_settings_file_with_a_named_group_that_may_write_is_refused_and_left() {
    let fake = with_list(0o700, posix_list((GROUP, READ_WRITE, DEVELOPERS)));

    assert_refused(&fake, ConfigFolder::Shared, ConfigPart::File);
}

/// The fake reads the folder as it reads the file, so the folder, checked
/// first, is the part refused.
#[test]
fn bitwires_own_settings_folder_with_a_named_user_who_may_write_is_refused_and_left() {
    let fake = with_list(0o700, posix_list((USER, READ_WRITE, MALLORY)));

    assert_refused(&fake, ConfigFolder::Own, ConfigPart::Folder);
}

#[test]
fn a_named_entry_of_the_users_own_that_may_write_is_repaired_and_read() {
    assert_repaired(
        &with_list(0o700, posix_list((USER, READ_WRITE, ANA))),
        ConfigFolder::Shared,
    );
}

/// `0660` in the user's own private group: its list decides (C4).
#[test]
fn a_private_group_settings_file_is_repaired_or_refused_by_its_lists_entries() {
    let private = |list| Fake {
        is_private_group: true,
        ..with_list(0o770, list)
    };

    assert_repaired(&private(posix_list((USER, READ, MALLORY))), ConfigFolder::Own);
    assert_refused(
        &private(posix_list((USER, READ_WRITE, MALLORY))),
        ConfigFolder::Own,
        ConfigPart::Folder,
    );
}

/// The data folder's lists are always Bitwire's to remove (C5, #594).
#[test]
fn a_data_folder_with_a_named_user_who_may_write_is_still_repaired() {
    let (_dir, path) = existing();
    let fake = with_list(0o700, posix_list((USER, READ_WRITE, MALLORY)));

    let made = ensure_dir_with(&fake, &path).map(|ensured| ensured.folder);

    assert!(matches!(made, Ok(Folder::Repaired)), "{made:?}");
    assert!(!fake.has_extended.get(), "the list is still there");
}
