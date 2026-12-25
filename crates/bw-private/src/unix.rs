//! Unix: the mode is given to the call that makes the thing, so the umask
//! can only take bits away and nothing is ever open to others; a folder is
//! then set to its full mode, which the umask may have narrowed, and read
//! back. A folder that was already there is repaired by dropping the bits
//! it gives others, and of any extended access list it has. Accounts and
//! groups are read with `getpwuid_r` and `getgrgid_r`, through nix.

use std::fs::{self, DirBuilder, File, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use nix::unistd::{Gid, Uid, User};

use crate::above::above_folder;
use crate::{
    Account, Accounts, Found, Group, Maker, Object, Owner, ROOT, UnixFolder, acl_native, is_owner_only_mode,
    is_safe_above, is_trusted_owner, lets_others_write_own, reported,
};

/// The mode of a folder made above the data folder, whatever the umask:
/// others may go through it, and only the user may change it.
const ABOVE: u32 = 0o755;

pub(crate) struct Native;

impl Maker for Native {
    type Protection = u32;

    fn protection(&self, object: Object) -> io::Result<u32> {
        Ok(match object {
            Object::Folder => 0o700,
            Object::File | Object::Pipe => 0o600,
        })
    }

    fn make_dir(&self, path: &Path, mode: &u32) -> io::Result<()> {
        DirBuilder::new().mode(*mode).create(path)
    }

    fn set_made(&self, path: &Path, mode: &u32) -> io::Result<()> {
        fs::set_permissions(path, Permissions::from_mode(*mode))
    }

    fn make_above(&self, path: &Path) -> io::Result<bool> {
        DirBuilder::new().mode(ABOVE).create(path)?;
        fs::set_permissions(path, Permissions::from_mode(ABOVE))?;
        Ok(is_owner_only_mode(fs::metadata(path)?.mode(), ABOVE))
    }

    fn make_file(&self, path: &Path, mode: &u32) -> io::Result<File> {
        File::options()
            .write(true)
            .create_new(true)
            .mode(*mode)
            .open(path)
    }

    fn folder(&self, path: &Path, mode: &u32) -> io::Result<Found> {
        read_folder(path, *mode, self)
    }

    fn is_own_made(&self, path: &Path) -> io::Result<bool> {
        let metadata = fs::symlink_metadata(path)?;
        Ok(metadata.is_dir() && reported::uid(path, metadata.uid()) == effective_uid())
    }

    fn link_owner(&self, path: &Path) -> io::Result<Option<Owner>> {
        let metadata = fs::symlink_metadata(path)?;
        Ok(metadata
            .file_type()
            .is_symlink()
            .then(|| owner(reported::uid(path, metadata.uid()))))
    }

    fn is_trusted_link(&self, path: &Path) -> io::Result<bool> {
        match fs::symlink_metadata(path) {
            Ok(metadata) => {
                let is_link = metadata.file_type().is_symlink();
                Ok(!is_link || is_trusted_owner(reported::uid(path, metadata.uid()), effective_uid()))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
            Err(error) => Err(error),
        }
    }

    /// A folder above is never changed: one whose access list lets anyone
    /// but the user or root change it is unsafe, as one whose mode does.
    fn is_safe_from(&self, path: &Path) -> io::Result<bool> {
        let user = effective_uid();
        for folder in path.ancestors() {
            let found = above_folder(folder, &fs::metadata(folder)?, self);
            if !is_safe_above(found, user, self) || acl_native::lets_others_change(folder, &[user, ROOT])? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn is_private_file(&self, file: &File, mode: &u32) -> io::Result<bool> {
        let metadata = file.metadata()?;
        Ok(owner(metadata.uid()) == Owner::User && is_owner_only_mode(metadata.mode(), *mode))
    }

    fn repair(&self, path: &Path, mode: &u32) -> io::Result<()> {
        let current = fs::metadata(path)?.mode();
        fs::set_permissions(path, Permissions::from_mode(current & mode))
    }

    fn strip_extended(&self, path: &Path) -> io::Result<()> {
        if acl_native::has_extended(path)? {
            acl_native::remove(path)?;
        }
        Ok(())
    }
}

impl Accounts for Native {
    fn user(&self, uid: u32) -> Option<Account> {
        let user = User::from_uid(Uid::from_raw(uid)).ok().flatten()?;
        Some(Account {
            name: user.name,
            gid: user.gid.as_raw(),
        })
    }

    fn group(&self, gid: u32) -> Option<Group> {
        let group = nix::unistd::Group::from_gid(Gid::from_raw(gid)).ok().flatten()?;
        Some(Group {
            name: group.name,
            members: group.mem,
        })
    }
}

/// The data folder at `path`, or a thing Bitwire keeps in it, owner-only
/// at `mode`, with `accounts` telling the user's private group. An
/// extended access list makes it open to others, to be repaired; whether
/// others may write in it is told by the mode's own entries
/// ([`lets_others_write_own`]).
pub(crate) fn read_folder(path: &Path, mode: u32, accounts: &impl Accounts) -> io::Result<Found> {
    let metadata = fs::metadata(path)?;
    let folder = base_folder(path, &metadata)?;
    Ok(Found {
        owner: owner(folder.uid),
        is_private: !folder.has_extended_acl && is_owner_only_mode(folder.mode, mode),
        others_can_write: lets_others_write_own(folder, effective_uid(), accounts),
    })
}

/// The folder at `path`, as `metadata` reads it, with its group bits as the
/// group's own entry gives them, not the mask a list shows there.
pub(crate) fn base_folder(path: &Path, metadata: &fs::Metadata) -> io::Result<UnixFolder> {
    Ok(UnixFolder {
        mode: reported::mode(path, acl_native::base_mode(path, metadata.mode())?),
        ..unix_folder(path, metadata)?
    })
}

/// The folder at `path`, as `metadata` reads it, and whether it has an
/// extended access list, read by its path.
pub(crate) fn unix_folder(path: &Path, metadata: &fs::Metadata) -> io::Result<UnixFolder> {
    Ok(UnixFolder {
        uid: reported::uid(path, metadata.uid()),
        gid: metadata.gid(),
        mode: reported::mode(path, metadata.mode()),
        has_extended_acl: acl_native::has_extended(path)?,
    })
}

/// A Unix owner is always there: a uid.
pub(crate) fn owner(uid: u32) -> Owner {
    if uid == effective_uid() {
        Owner::User
    } else {
        Owner::Other
    }
}

pub(crate) fn effective_uid() -> u32 {
    nix::unistd::geteuid().as_raw()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use std::os::unix::fs::MetadataExt;

    use super::{Native, effective_uid};
    use crate::{Accounts, Maker, Owner, ROOT, is_owner_only_mode};

    /// A link root made, there on every machine these tests run on. On
    /// macOS what it names is root's too, so the start refuses it even with
    /// the link unread: this reads the link itself.
    const ROOTS_LINK: &str = if cfg!(target_os = "macos") {
        "/tmp"
    } else {
        "/dev/fd"
    };

    #[test]
    fn a_link_is_read_by_its_own_owner() {
        let expected = if effective_uid() == ROOT {
            Owner::User
        } else {
            Owner::Other
        };

        let owner = Native.link_owner(Path::new(ROOTS_LINK)).expect("the link reads");

        assert_eq!(owner, Some(expected));
    }

    /// The umask can only take bits from the mode a folder is made with, so
    /// under the usual `022` one made with more than its mode would show it.
    #[test]
    fn a_folder_is_made_with_no_more_than_its_mode() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("data");

        Native.make_dir(&path, &0o700).expect("make the folder");

        let mode = std::fs::metadata(&path).expect("metadata").mode();
        assert!(is_owner_only_mode(mode, 0o700), "{mode:o}");
    }

    #[test]
    fn root_and_its_group_are_found() {
        let root = Native.user(ROOT).expect("root is in every account database");
        let group = Native.group(root.gid).expect("its primary group");

        assert_eq!((root.name.as_str(), root.gid), ("root", 0));
        assert_eq!(
            group.name,
            if cfg!(target_os = "macos") {
                "wheel"
            } else {
                "root"
            }
        );
    }

    /// The members of root's group as the system's own tool lists them
    /// (`root` in macOS's `wheel`; none in Linux's `root`, as a rule).
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_groups_members_are_the_ones_the_system_lists() {
        let group = Native.group(ROOT).expect("root's group");

        let mut found = group.members;
        let mut listed = members_listed_for_root_group();
        found.sort();
        listed.sort();
        assert_eq!(found, listed);
    }

    #[cfg(target_os = "linux")]
    fn members_listed_for_root_group() -> Vec<String> {
        let line = run(std::process::Command::new("getent").args(["group", "0"]));
        let members = line.trim().rsplit(':').next().unwrap_or_default();
        members
            .split(',')
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    #[cfg(target_os = "macos")]
    fn members_listed_for_root_group() -> Vec<String> {
        let text = run(std::process::Command::new("dscacheutil").args(["-q", "group", "-a", "gid", "0"]));
        let users = text.lines().find_map(|line| line.strip_prefix("users:"));
        users
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn run(command: &mut std::process::Command) -> String {
        let output = command.output().expect("the system's group tool runs");
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).expect("its output is text")
    }

    #[test]
    fn a_folder_is_no_link() {
        let owner = Native.link_owner(Path::new("/")).expect("the root folder reads");

        assert_eq!(owner, None);
    }
}
