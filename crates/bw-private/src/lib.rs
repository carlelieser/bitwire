//! Owner-only creation, the Platform layer (ARCHITECTURE §3): folders,
//! files and, on Windows, pipes made private to the user Bitwire runs as
//! from the moment they exist. On Unix a folder is made with mode `0700`
//! and a file with `0600`; on Windows each is made with a protected access
//! list giving the user and SYSTEM full access ([`owner_only_entries`]).
//! Nothing is made private after it is made, so nothing is ever briefly
//! open to others, and nothing this crate did not make is changed.

mod entries;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::fs::File;
use std::io;
use std::path::Path;

pub use entries::{Access, Entry, Object, OwnerOnly, Trustee, UserSid, owner_only_entries};
#[cfg(unix)]
use unix::Native;
#[cfg(windows)]
use windows::Native;
#[cfg(windows)]
pub use windows::{SecurityAttributes, current_user_sid, pipe_security};

/// Makes the folder `path` owner-only, and any folder missing above it as
/// the system makes folders. A folder already at `path` is left as it is.
pub fn create_dir_private(path: &Path) -> io::Result<()> {
    create_dir_with(&Native, path)
}

/// Makes the file `path` owner-only and opens it for writing. A file
/// already there is refused (`AlreadyExists`) and left as it is: its access
/// is not this crate's to vouch for.
pub fn create_file_private(path: &Path) -> io::Result<File> {
    create_file_with(&Native, path)
}

/// How one system makes a thing owner-only: the protection first, then the
/// thing, made with it.
trait Maker {
    type Protection;

    fn protection(&self, object: Object) -> io::Result<Self::Protection>;
    fn make_dir(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    fn make_file(&self, path: &Path, protection: &Self::Protection) -> io::Result<File>;
}

fn create_dir_with(maker: &impl Maker, path: &Path) -> io::Result<()> {
    let protection = maker.protection(Object::Folder)?;
    if let Some(above) = path.parent() {
        std::fs::create_dir_all(above)?;
    }
    match maker.make_dir(path, &protection) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        made => made,
    }
}

fn create_file_with(maker: &impl Maker, path: &Path) -> io::Result<File> {
    let protection = maker.protection(Object::File)?;
    maker.make_file(path, &protection)
}

#[cfg(test)]
mod tests;
