//! Unix: the mode is given to the call that makes the thing, so the umask
//! can only take bits away, and nothing is set afterwards.

use std::fs::{DirBuilder, File};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use crate::{Maker, Object};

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
}
