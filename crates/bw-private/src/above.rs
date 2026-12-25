//! A folder above the data folder as the shared walk reads it, for the
//! engine's start and every client alike: by its mode, whose group bits
//! show a named entry through the mask, and by its access list only when
//! that list decides whether it passes (#566).

use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::unix::effective_uid;
use crate::{Accounts, UnixFolder, acl_native, is_decided_by_access_list, reported};

/// The folder at `path`, as `metadata` reads it; its access list is read
/// only when [`is_decided_by_access_list`], and one that cannot be read
/// keeps it from passing.
pub(crate) fn above_folder(path: &Path, metadata: &Metadata, accounts: &impl Accounts) -> UnixFolder {
    let folder = UnixFolder {
        uid: reported::uid(path, metadata.uid()),
        gid: metadata.gid(),
        mode: reported::mode(path, metadata.mode()),
        has_extended_acl: false,
    };
    if is_decided_by_access_list(folder, effective_uid(), accounts) {
        folder.with_access_list(&acl_native::access_list(path))
    } else {
        folder
    }
}

/// Real folders and real POSIX lists: macOS cannot set one, so Linux only.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::Path;

    use rustix::fs::{XattrFlags, setxattr};

    use super::above_folder;
    use crate::unix::effective_uid;
    use crate::{Account, Accounts, Group, is_safe_above};

    /// An account database in which the folder's group is the user's own
    /// private group, whatever this machine's is.
    struct Private {
        gid: u32,
    }

    impl Accounts for Private {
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

    const NO_ID: u32 = u32::MAX;
    const NOBODY: u32 = 65_534;

    /// Gives the folder at `path` a `system.posix_acl_access` with a named
    /// user who may write, and the mask `mask`: the owner, the user, the
    /// group, the mask, others.
    fn set_named_list(path: &Path, mask: u16) {
        let entries = [
            (0x01, 7, NO_ID),
            (0x02, 7, NOBODY),
            (0x04, 7, NO_ID),
            (0x10, mask, NO_ID),
            (0x20, 0, NO_ID),
        ];
        let mut bytes = 2_u32.to_le_bytes().to_vec();
        for (tag, perm, id) in entries {
            bytes.extend(u16::to_le_bytes(tag));
            bytes.extend(u16::to_le_bytes(perm));
            bytes.extend(u32::to_le_bytes(id));
        }
        setxattr(path, "system.posix_acl_access", &bytes, XattrFlags::empty())
            .expect("a named user's entry is set");
    }

    fn passes(path: &Path) -> bool {
        let metadata = fs::metadata(path).expect("the folder reads");
        let private = Private { gid: metadata.gid() };
        is_safe_above(above_folder(path, &metadata, &private), effective_uid(), &private)
    }

    #[test]
    fn a_private_group_folder_above_with_a_named_users_entry_is_refused() {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::set_permissions(dir.path(), Permissions::from_mode(0o770)).expect("group-writable");
        assert!(passes(dir.path()), "no entry beyond the mode's three");

        set_named_list(dir.path(), 7);

        assert!(!passes(dir.path()));
    }

    #[test]
    fn a_folder_above_its_group_may_not_write_in_passes_with_a_named_users_entry() {
        let dir = tempfile::tempdir().expect("temp dir");
        set_named_list(dir.path(), 5);

        let mode = fs::metadata(dir.path()).expect("the folder reads").mode();
        assert_eq!(mode & 0o070, 0o050, "the mask shows in the group bits");
        assert!(passes(dir.path()));
    }
}
