//! A path as the text a column keeps. A path that is not valid Unicode has
//! no text that names it exactly, and a lossy copy would name another file
//! (#598), so its write is refused and the commit writes nothing.

use std::fmt;
use std::path::Path;

/// The refusal of a write that holds a path that is not valid Unicode.
#[derive(Debug)]
pub struct PathNotUnicode;

impl fmt::Display for PathNotUnicode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a path is not valid Unicode")
    }
}

impl std::error::Error for PathNotUnicode {}

pub fn path_text(path: &Path) -> rusqlite::Result<&str> {
    path.to_str()
        .ok_or_else(|| rusqlite::Error::ToSqlConversionFailure(Box::new(PathNotUnicode)))
}

/// Whether `error` is the refusal of a path that is not valid Unicode.
pub fn is_path_not_unicode(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::ToSqlConversionFailure(cause) if cause.is::<PathNotUnicode>())
}
