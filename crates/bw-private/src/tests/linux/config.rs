//! `config.toml` and Bitwire's own folder for it with real POSIX lists
//! (A-167, #648): a list that lets `nobody` write is refused and left; one
//! that lets `nobody` only read is removed.

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::{PrivateGroup, group_list, list, mode, nobodys_list, owned_nobodys_list, set_list};
use crate::acl_native::{ACCESS, DEFAULT, access_list};
use crate::config::{ConfigFolder, ConfigPart, ConfigState, ListedWriters, SystemOwners, ensure_config_with};
use crate::unix::effective_uid;
use crate::{ensure_config_private, list_lets_others_write};

impl ListedWriters for PrivateGroup {
    fn lets_others_write_by_list(&self, path: &Path) -> bool {
        list_lets_others_write(&access_list(path), effective_uid(), self)
    }
}

impl SystemOwners for PrivateGroup {
    fn is_system_owned(&self, path: &Path) -> std::io::Result<bool> {
        crate::Native.is_system_owned(path)
    }
}

/// Bitwire's own folder, owner-only, holding `config.toml` at `mode`.
fn settings(mode: u32) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("bitwire");
    fs::create_dir(&folder).expect("its own folder");
    fs::set_permissions(&folder, Permissions::from_mode(0o700)).expect("owner-only");
    let file = folder.join("config.toml");
    fs::write(&file, "").expect("a settings file");
    fs::set_permissions(&file, Permissions::from_mode(mode)).expect("its mode");
    (dir, file)
}

fn folder_of(file: &Path) -> &Path {
    file.parent().expect("its folder")
}

#[test]
fn a_settings_file_nobody_may_write_by_its_list_is_refused_and_left() {
    let (_dir, file) = settings(0o600);
    let settings_list = owned_nobodys_list(0o6, 0o6);
    set_list(&file, ACCESS, &settings_list);

    let state = ensure_config_private(&file, ConfigFolder::Own);

    assert_eq!(state, Err(ConfigPart::File));
    assert_eq!(list(&file, ACCESS), Some(settings_list));
    assert_eq!(mode(&file), 0o660, "the mask shows in the group bits");
}

#[test]
fn bitwires_own_settings_folder_nobody_may_write_by_its_list_is_refused_and_left() {
    let (_dir, file) = settings(0o600);
    set_list(folder_of(&file), ACCESS, &nobodys_list(0o7));

    let state = ensure_config_private(&file, ConfigFolder::Own);

    assert_eq!(state, Err(ConfigPart::Folder));
    assert_eq!(list(folder_of(&file), ACCESS), Some(nobodys_list(0o7)));
}

#[test]
fn a_settings_file_nobody_may_only_read_by_its_list_has_it_removed_and_is_read() {
    let (_dir, file) = settings(0o600);
    set_list(&file, ACCESS, &nobodys_list(0o4));

    let state = ensure_config_private(&file, ConfigFolder::Own);

    assert_eq!(state, Ok(ConfigState::Private));
    assert_eq!(list(&file, ACCESS), None);
    assert_eq!(mode(&file), 0o600);
}

/// A default list passes entries only to what is made later.
#[test]
fn bitwires_own_settings_folder_with_a_default_list_has_its_lists_removed() {
    let (_dir, file) = settings(0o600);
    set_list(folder_of(&file), DEFAULT, &nobodys_list(0o7));

    let state = ensure_config_private(&file, ConfigFolder::Own);

    assert_eq!(state, Ok(ConfigState::Private));
    assert_eq!(
        (list(folder_of(&file), ACCESS), list(folder_of(&file), DEFAULT)),
        (None, None)
    );
}

/// `0660` in the user's own private group: its list decides.
fn private_group_settings(rights: u16) -> (tempfile::TempDir, PathBuf, PrivateGroup) {
    let (dir, file) = settings(0o660);
    set_list(&file, ACCESS, &group_list(rights));
    let gid = std::os::unix::fs::MetadataExt::gid(&fs::metadata(&file).expect("the file reads"));
    (dir, file, PrivateGroup { gid })
}

#[test]
fn a_private_group_settings_file_nobody_may_only_read_is_repaired_and_read() {
    let (_dir, file, accounts) = private_group_settings(0o4);

    let state = ensure_config_with(&accounts, &file, ConfigFolder::Shared);

    assert_eq!(state, Ok(ConfigState::Private));
    assert_eq!((list(&file, ACCESS), mode(&file)), (None, 0o600));
}

#[test]
fn a_private_group_settings_file_nobody_may_write_is_refused_and_left() {
    let (_dir, file, accounts) = private_group_settings(0o6);

    let state = ensure_config_with(&accounts, &file, ConfigFolder::Shared);

    assert_eq!(state, Err(ConfigPart::File));
    assert_eq!(list(&file, ACCESS), Some(group_list(0o6)));
}
