//! The one trait each system implements to make things owner-only: the
//! protection first, then the thing, made with it; and what a thing reads
//! back as.

use std::fs::File;
use std::io;
use std::path::Path;

use crate::{Found, Object, Owner};

pub(crate) trait Maker {
    type Protection;

    fn protection(&self, object: Object) -> io::Result<Self::Protection>;
    fn make_dir(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// The system (the umask) may have narrowed it as it was made.
    fn set_made(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// False when it reads back open to others' writes.
    fn make_above(&self, path: &Path) -> io::Result<bool>;
    /// Read without following a link.
    fn is_own_made(&self, path: &Path) -> io::Result<bool>;
    fn make_file(&self, path: &Path, protection: &Self::Protection) -> io::Result<File>;
    /// `path` has no link in it.
    fn folder(&self, path: &Path, protection: &Self::Protection) -> io::Result<Found>;
    /// None when it is no link.
    fn link_owner(&self, path: &Path) -> io::Result<Option<Owner>>;
    /// No link, nothing at all, or a link the user or the system owns
    /// ([`is_trusted_owner`], [`is_trusted_link_owner`]).
    fn is_trusted_link(&self, path: &Path) -> io::Result<bool>;
    /// Neither the folder nor any folder above it lets another user replace
    /// what it holds. `path` has no link in it.
    fn is_safe_from(&self, path: &Path) -> io::Result<bool>;
    fn is_private_file(&self, file: &File, protection: &Self::Protection) -> io::Result<bool>;
    /// Keeps the owner and takes nothing from the user.
    fn repair(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// Removes the extended access list kept beside the mode on macOS and
    /// Linux; nothing where the protection itself is the access list.
    fn strip_extended(&self, path: &Path) -> io::Result<()>;
}
