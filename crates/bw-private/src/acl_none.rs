//! A Unix other than macOS and Linux: extended access lists are not read,
//! and the mode alone decides (ARCHITECTURE §9.1, known limits).

use std::io;
use std::path::Path;

pub(crate) fn has_extended(_: &Path) -> io::Result<bool> {
    Ok(false)
}

pub(crate) fn lets_others_change(_: &Path, _: &[u32]) -> io::Result<bool> {
    Ok(false)
}

pub(crate) fn base_mode(_: &Path, mode: u32) -> io::Result<u32> {
    Ok(mode)
}

pub(crate) fn remove(_: &Path) -> io::Result<()> {
    Ok(())
}
