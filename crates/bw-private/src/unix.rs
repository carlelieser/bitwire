//! Unix: the mode is given to the call that makes the thing, so the umask
//! can only take bits away, and nothing this crate makes is set
//! afterwards. A folder that was already there is repaired by dropping the
//! bits it gives others.

use std::fs::{self, DirBuilder, File, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use crate::{Found, Maker, Object, Owner, is_owner_only_mode, is_safe_above, lets_others_write_mode};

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

    fn make_file(&self, path: &Path, mode: &u32) -> io::Result<File> {
        File::options()
            .write(true)
            .create_new(true)
            .mode(*mode)
            .open(path)
    }

    fn folder(&self, path: &Path, mode: &u32) -> io::Result<Found> {
        let metadata = fs::metadata(path)?;
        Ok(Found {
            owner: owner(metadata.uid()),
            is_private: is_owner_only_mode(metadata.mode(), *mode),
            others_can_write: lets_others_write_mode(metadata.mode()),
        })
    }

    fn link_owner(&self, path: &Path) -> io::Result<Option<Owner>> {
        let metadata = fs::symlink_metadata(path)?;
        Ok(metadata.file_type().is_symlink().then(|| owner(metadata.uid())))
    }

    fn is_safe_above(&self, path: &Path) -> io::Result<bool> {
        for above in path.ancestors().skip(1) {
            let metadata = fs::metadata(above)?;
            let is_trusted = metadata.uid() == ROOT || owner(metadata.uid()) == Owner::User;
            if !is_safe_above(is_trusted, metadata.mode()) {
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
}

const ROOT: u32 = 0;

/// A Unix owner is always there: a uid.
fn owner(uid: u32) -> Owner {
    if uid == effective_uid() {
        Owner::User
    } else {
        Owner::Other
    }
}

#[allow(unsafe_code, reason = "std gives no way to ask who the process runs as")]
fn effective_uid() -> u32 {
    // SAFETY: the signature is the C library's, which std already links:
    // `uid_t` is 32 bits on every Unix Bitwire builds for, and POSIX says
    // geteuid always succeeds and touches no memory, so it is safe to call.
    unsafe extern "C" {
        safe fn geteuid() -> u32;
    }
    geteuid()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Native, ROOT, effective_uid};
    use crate::{Maker, Owner};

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

    #[test]
    fn a_folder_is_no_link() {
        let owner = Native.link_owner(Path::new("/")).expect("the root folder reads");

        assert_eq!(owner, None);
    }
}
