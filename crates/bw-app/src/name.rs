//! Names a new job shows before its probe suggests a better one.

use bw_core::filename::sanitize;
use bw_core::locator::Locator;

/// The name a new job shows before its probe suggests a better one.
pub(crate) fn from_locator(locator: &Locator) -> String {
    let segment = match locator {
        Locator::Url(url) => url.path_segments().and_then(|mut segments| segments.next_back()),
        Locator::File(path) => path.file_name().and_then(|name| name.to_str()),
        Locator::Magnet(_) => None,
    };
    sanitize(segment.unwrap_or_default())
}
