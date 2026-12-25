//! A path that is not valid Unicode has no text that names it exactly, and
//! a lossy copy would name another file, so its write is refused.

use std::fmt;
use std::path::Path;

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

pub fn is_path_not_unicode(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::ToSqlConversionFailure(cause) if cause.is::<PathNotUnicode>())
}
