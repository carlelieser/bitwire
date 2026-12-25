//! Real folders and real POSIX lists, set as `nobody`'s entries (#586).
//! A folder of the user's own private group is read with an account book
//! that says so ([`PrivateGroup`]), whatever this machine's accounts are.

use std::ffi::CStr;
use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use rustix::fs::{XattrFlags, getxattr, setxattr};
use rustix::io::Errno;

use crate::acl_native::{ACCESS, DEFAULT};
use crate::unix::read_folder;
use crate::{
    Account, Accounts, CheckedFolder, Folder, Found, Group, Maker, Native, Object, Owner, ensure_dir_private,
    ensure_dir_with,
};

mod config;

/// The system, in every call, with an account book in which the folder's
/// group, `gid`, is the user's own private group.
struct PrivateGroup {
    gid: u32,
}

impl Accounts for PrivateGroup {
    fn user(&self, _: u32) -> Option<Account> {
        Some(Account {
            name: "ana".to_owned(),
            gid: self.gid,
        })
    }

    fn group(&self, _: u32) -> Option<Group> {
        Some(Group {
            name: "ana".to_owned(),
            members: Vec::new(),
        })
    }
}

impl Maker for PrivateGroup {
    type Protection = u32;

    fn protection(&self, object: Object) -> io::Result<u32> {
        Native.protection(object)
    }

    fn make_dir(&self, path: &Path, mode: &u32) -> io::Result<()> {
        Native.make_dir(path, mode)
    }

    fn set_made(&self, path: &Path, mode: &u32) -> io::Result<()> {
        Native.set_made(path, mode)
    }

    fn make_above(&self, path: &Path) -> io::Result<bool> {
        Native.make_above(path)
    }

    fn is_own_made(&self, path: &Path) -> io::Result<bool> {
        Native.is_own_made(path)
    }

    fn make_file(&self, path: &Path, mode: &u32) -> io::Result<File> {
        Native.make_file(path, mode)
    }

    fn folder(&self, path: &Path, mode: &u32) -> io::Result<Found> {
        read_folder(path, *mode, self)
    }

    fn link_owner(&self, path: &Path) -> io::Result<Option<Owner>> {
        Native.link_owner(path)
    }

    fn is_trusted_link(&self, path: &Path) -> io::Result<bool> {
        Native.is_trusted_link(path)
    }

    fn is_safe_from(&self, path: &Path) -> io::Result<bool> {
        Native.is_safe_from(path)
    }

    fn is_private_file(&self, file: &File, mode: &u32) -> io::Result<bool> {
        Native.is_private_file(file, mode)
    }

    fn repair(&self, path: &Path, mode: &u32) -> io::Result<()> {
        Native.repair(path, mode)
    }

    fn strip_extended(&self, path: &Path) -> io::Result<()> {
        Native.strip_extended(path)
    }
}

const NO_ID: u32 = u32::MAX;
const NOBODY: u32 = 65_534;
const USER: u16 = 0x02;
const MASK: u16 = 0x10;
const WRITE: u16 = 0o2;

/// A list in which the owner may do all, `nobody` and the mask
/// `rights`, and the group and others nothing.
fn nobodys_list(rights: u16) -> Vec<u8> {
    owned_nobodys_list(0o7, rights)
}

/// As [`nobodys_list`], with the owner's rights `owner`: a settings file,
/// which needs no execute, gives its owner `0o6`.
fn owned_nobodys_list(owner: u16, rights: u16) -> Vec<u8> {
    list_of([
        (0x01, owner, NO_ID),
        (USER, rights, NOBODY),
        (0x04, 0, NO_ID),
        (MASK, rights, NO_ID),
        (0x20, 0, NO_ID),
    ])
}

/// The list `setfacl -m u:nobody:<rights>` gives a `0770` folder: the
/// owner and the group may do all, `nobody` `rights`, under a mask of all.
fn group_list(rights: u16) -> Vec<u8> {
    list_of([
        (0x01, 7, NO_ID),
        (USER, rights, NOBODY),
        (0x04, 7, NO_ID),
        (MASK, 7, NO_ID),
        (0x20, 0, NO_ID),
    ])
}

/// The version, then the tag, rights and id of each entry, little-endian.
fn list_of(entries: [(u16, u16, u32); 5]) -> Vec<u8> {
    let mut bytes = 2_u32.to_le_bytes().to_vec();
    for (tag, perm, id) in entries {
        bytes.extend(u16::to_le_bytes(tag));
        bytes.extend(u16::to_le_bytes(perm));
        bytes.extend(u32::to_le_bytes(id));
    }
    bytes
}

fn set_list(path: &Path, name: &CStr, bytes: &[u8]) {
    setxattr(path, name, bytes, XattrFlags::empty()).expect("the list is set");
}

/// The list `name` of `path`; none when it has none.
fn list(path: &Path, name: &CStr) -> Option<Vec<u8>> {
    let mut buffer = [0_u8; 256];
    match getxattr(path, name, &mut buffer[..]) {
        Ok(length) => Some(buffer[..length].to_vec()),
        Err(Errno::NODATA) => None,
        Err(error) => panic!("{name:?} of {} reads: {error}", path.display()),
    }
}

/// The rights of the first entry tagged `tag` in the list `bytes`.
fn rights_of(bytes: &[u8], tag: u16) -> Option<u16> {
    bytes[4..]
        .chunks_exact(8)
        .find(|entry| u16::from_le_bytes([entry[0], entry[1]]) == tag)
        .map(|entry| u16::from_le_bytes([entry[2], entry[3]]))
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).expect("the folder reads").permissions().mode() & 0o777
}

fn state_of(path: &Path) -> Result<Folder, crate::Refusal> {
    ensure_dir_private(path).map(|ensured| ensured.folder)
}

#[test]
fn a_data_folder_with_a_default_list_has_both_lists_removed_and_starts() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    fs::create_dir(&path).expect("an earlier folder");
    fs::set_permissions(&path, Permissions::from_mode(0o700)).expect("owner-only");
    set_list(&path, ACCESS, &nobodys_list(0o5));
    set_list(&path, DEFAULT, &nobodys_list(0o7));

    let state = state_of(&path);

    assert!(matches!(state, Ok(Folder::Repaired)), "{state:?}");
    assert_eq!(mode(&path), 0o700);
    assert_eq!((list(&path, ACCESS), list(&path, DEFAULT)), (None, None));
}

/// The level made above keeps what it inherits, but is made `0755`,
/// which sets its mask to `r-x` (#583).
#[test]
fn under_a_default_list_the_level_made_above_grants_no_write_and_the_data_folder_has_no_list() {
    let dir = tempfile::tempdir().expect("temp dir");
    set_list(dir.path(), DEFAULT, &nobodys_list(0o7));
    let level = dir.path().join("level");
    let path = level.join("data");

    let state = state_of(&path);

    assert!(matches!(state, Ok(Folder::Made)), "{state:?}");
    assert_eq!(mode(&path), 0o700);
    assert_eq!((list(&path, ACCESS), list(&path, DEFAULT)), (None, None));
    assert_eq!(mode(&level), 0o755);
    let inherited = list(&level, ACCESS).expect("the level inherits nobody's entry");
    let named = rights_of(&inherited, USER).expect("nobody's entry");
    let mask = rights_of(&inherited, MASK).expect("its mask");
    assert_eq!(named & mask & WRITE, 0, "nobody may write in the level");
}

/// A `0770` data folder, and the account book in which its group is the
/// user's own private group.
fn private_group_folder() -> (tempfile::TempDir, PathBuf, PrivateGroup) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    fs::create_dir(&path).expect("an earlier folder");
    fs::set_permissions(&path, Permissions::from_mode(0o770)).expect("group-writable");
    let gid = fs::metadata(&path).expect("the folder reads").gid();
    (dir, path, PrivateGroup { gid })
}

/// The engine's start repairs the folder, and leaves no list on it.
fn assert_repaired(accounts: &PrivateGroup, path: &Path) {
    let state = ensure_dir_with(accounts, path).map(|ensured| ensured.folder);

    assert!(matches!(state, Ok(Folder::Repaired)), "{state:?}");
    assert_eq!((list(path, ACCESS), list(path, DEFAULT)), (None, None));
}

#[test]
fn a_private_group_data_folder_with_only_a_default_list_is_repaired_to_0700_and_starts() {
    let (_dir, path, accounts) = private_group_folder();
    set_list(&path, DEFAULT, &nobodys_list(0o7));

    assert_repaired(&accounts, &path);

    assert_eq!(mode(&path), 0o700);
}

#[test]
fn a_private_group_data_folder_with_a_named_access_entry_is_repaired_to_0700_and_starts() {
    let (_dir, path, accounts) = private_group_folder();
    set_list(&path, ACCESS, &group_list(0o5));
    assert_eq!(mode(&path), 0o770, "the mask shows in the group bits");

    assert_repaired(&accounts, &path);

    assert_eq!(mode(&path), 0o700);
}

#[test]
fn a_private_group_data_folder_with_no_list_starts_owner_only() {
    let (_dir, path, accounts) = private_group_folder();

    assert_repaired(&accounts, &path);

    assert_eq!(mode(&path), 0o700);
}

/// A named entry that may write shows in the group bits through the mask;
/// the engine's start would remove the list, so a client only reads.
#[test]
fn the_check_opens_an_owner_only_data_folder_with_a_named_entry_to_read_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("data");
    fs::create_dir(&path).expect("an earlier folder");
    fs::set_permissions(&path, Permissions::from_mode(0o700)).expect("owner-only");
    set_list(&path, ACCESS, &nobodys_list(0o7));

    let checked = CheckedFolder::open(&path);

    let Ok(checked) = checked else {
        panic!("{checked:?}");
    };
    assert!(!checked.can_write(), "a folder still to repair is written in");
    let made = checked.folder("crashes").map(drop);
    assert!(
        matches!(&made, Err(error) if error.kind() == io::ErrorKind::PermissionDenied),
        "{made:?}"
    );
    assert!(!path.join("crashes").exists(), "a folder was made in it");
    assert!(list(&path, ACCESS).is_some(), "the check removed the list");
    assert_eq!(mode(&path), 0o770);
}
