//! Real folders and real POSIX lists, set as `nobody`'s entries (#586).

use std::ffi::CStr;
use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rustix::fs::{XattrFlags, getxattr, setxattr};
use rustix::io::Errno;

use crate::acl_native::{ACCESS, DEFAULT};
use crate::{Folder, ensure_dir_private};

const NO_ID: u32 = u32::MAX;
const NOBODY: u32 = 65_534;
const USER: u16 = 0x02;
const MASK: u16 = 0x10;
const WRITE: u16 = 0o2;

/// A list in which the owner may do all, `nobody` and the mask
/// `rights`, and the group and others nothing.
fn nobodys_list(rights: u16) -> Vec<u8> {
    let entries = [
        (0x01, 7, NO_ID),
        (USER, rights, NOBODY),
        (0x04, 0, NO_ID),
        (MASK, rights, NO_ID),
        (0x20, 0, NO_ID),
    ];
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
