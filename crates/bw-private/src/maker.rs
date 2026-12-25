//! The one trait each system implements to make things owner-only: the
//! protection first, then the thing, made with it; and what a thing reads
//! back as.

use std::fs::File;
use std::io;
use std::path::Path;

use crate::{Found, Object, Owner};

/// How one system makes a thing owner-only: the protection first, then the
/// thing, made with it; and what a thing reads back as.
pub(crate) trait Maker {
    type Protection;

    fn protection(&self, object: Object) -> io::Result<Self::Protection>;
    fn make_dir(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// Gives the folder just made at `path` its full protection, which the
    /// system may have narrowed as it made it (the umask).
    fn set_made(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// Makes one folder missing above the data folder; false when it reads
    /// back open to others' writes.
    fn make_above(&self, path: &Path) -> io::Result<bool>;
    /// Whether what is at `path`, read without a link followed, is a folder
    /// of the user's: what a folder just made must still be.
    fn is_own_made(&self, path: &Path) -> io::Result<bool>;
    fn make_file(&self, path: &Path, protection: &Self::Protection) -> io::Result<File>;
    /// The folder at `path`, a path with no link in it.
    fn folder(&self, path: &Path, protection: &Self::Protection) -> io::Result<Found>;
    /// The owner of the link at `path` itself; none when it is no link.
    fn link_owner(&self, path: &Path) -> io::Result<Option<Owner>>;
    /// Whether what is at `path`, above the data folder, keeps it from
    /// others: no link, nothing at all, or a link the user or the system
    /// owns ([`is_trusted_owner`], [`is_trusted_link_owner`]).
    fn is_trusted_link(&self, path: &Path) -> io::Result<bool>;
    /// Neither the folder `path`, a path with no link in it, nor any folder
    /// above it lets another user replace what it holds.
    fn is_safe_from(&self, path: &Path) -> io::Result<bool>;
    fn is_private_file(&self, file: &File, protection: &Self::Protection) -> io::Result<bool>;
    /// Makes the user's folder owner-only, keeping its owner and taking
    /// nothing from the user.
    fn repair(&self, path: &Path, protection: &Self::Protection) -> io::Result<()>;
    /// Removes the whole extended access list of the user's thing at
    /// `path`, kept beside its mode on macOS and Linux (A-167); nothing
    /// where the protection itself is the access list.
    fn strip_extended(&self, path: &Path) -> io::Result<()>;
}
