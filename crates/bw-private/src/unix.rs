//! Unix: the mode is given to the call that makes the thing, so the umask
//! can only take bits away, and nothing this crate makes is set
//! afterwards. A folder that was already there is repaired by dropping the
//! bits it gives others.

use std::fs::{self, DirBuilder, File, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use crate::{Found, Maker, Object, is_owner_only_mode};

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
            is_own: metadata.uid() == effective_uid(),
            is_private: is_owner_only_mode(metadata.mode(), *mode),
        })
    }

    fn is_private_file(&self, file: &File, mode: &u32) -> io::Result<bool> {
        Ok(is_owner_only_mode(file.metadata()?.mode(), *mode))
    }

    fn repair(&self, path: &Path, mode: &u32) -> io::Result<()> {
        let current = fs::metadata(path)?.mode();
        fs::set_permissions(path, Permissions::from_mode(current & mode))
    }
}

#[allow(unsafe_code, reason = "std gives no way to ask who the process runs as")]
fn effective_uid() -> u32 {
    unsafe extern "C" {
        // The C library std already links; `uid_t` is 32 bits on every
        // Unix Bitwire builds for.
        safe fn geteuid() -> u32;
    }
    geteuid()
}
