//! A first, conservative file name. The full sanitizer (NFR-S5, reserved
//! names, Unicode normalization) lands in v0.1 phase 4.

use bw_core::locator::Locator;

const FALLBACK: &str = "download";

/// The last path component of `suggested`, without control characters or
/// trailing dots and spaces; never empty, `.`, or `..`.
pub(crate) fn file_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let visible: String = last.chars().filter(|character| !character.is_control()).collect();
    let trimmed = visible.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        FALLBACK.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// The name a new job shows before its probe suggests a better one.
pub(crate) fn from_locator(locator: &Locator) -> String {
    let segment = match locator {
        Locator::Url(url) => url.path_segments().and_then(|mut segments| segments.next_back()),
        Locator::File(path) => path.file_name().and_then(|name| name.to_str()),
        Locator::Magnet(_) => None,
    };
    file_name(segment.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn traversal_and_separators_are_dropped() {
        assert_eq!(file_name("../../.bashrc"), ".bashrc");
        assert_eq!(file_name("..\\..\\evil.exe"), "evil.exe");
        assert_eq!(file_name(".."), "download");
    }

    #[test]
    fn control_characters_and_trailing_dots_are_removed() {
        assert_eq!(file_name("re\u{7}port.pdf. "), "report.pdf");
        assert_eq!(file_name(""), "download");
    }
}
