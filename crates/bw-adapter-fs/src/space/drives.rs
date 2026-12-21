//! Windows volume names from path text, so tests can feed any drive's.

const VERBATIM: &str = r"\\?\";
const VERBATIM_UNC: &str = r"\\?\UNC\";

/// `path` without the `\\?\` prefix that `canonicalize` adds, which the
/// volume functions and people do not want: `\\?\D:\x` is `D:\x` and
/// `\\?\UNC\server\share\x` is `\\server\share\x`.
pub(super) fn plain(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(VERBATIM_UNC) {
        return format!(r"\\{rest}");
    }
    path.strip_prefix(VERBATIM).unwrap_or(path).to_owned()
}

/// What to call a volume: its label, else the root it is mounted at, which
/// is a drive such as `D:`, a share, or a folder a volume is mounted in.
pub(super) fn name(root: &str, label: &str) -> String {
    if label.is_empty() {
        root.trim_end_matches('\\').to_owned()
    } else {
        label.to_owned()
    }
}

/// The root of the volume holding `path` by its text alone: `D:\` for a
/// path on drive `D`, `\\server\share\` for a share path, else `None`.
pub(super) fn root_of(path: &str) -> Option<String> {
    let plain = plain(path);
    if let Some(share) = plain.strip_prefix(r"\\") {
        let mut parts = share.split('\\').filter(|part| !part.is_empty());
        return Some(format!(r"\\{}\{}\", parts.next()?, parts.next()?));
    }
    let mut chars = plain.chars();
    let letter = chars.next().filter(char::is_ascii_alphabetic)?;
    (chars.next() == Some(':')).then(|| format!("{}:\\", letter.to_ascii_uppercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verbatim_prefix_is_dropped() {
        assert_eq!(plain(r"\\?\D:\Downloads"), r"D:\Downloads");
        assert_eq!(plain(r"\\?\UNC\nas\media\x"), r"\\nas\media\x");
        assert_eq!(plain(r"C:\Users"), r"C:\Users");
    }

    #[test]
    fn a_drive_path_has_the_drive_as_its_root() {
        assert_eq!(root_of(r"\\?\d:\Downloads\x").as_deref(), Some(r"D:\"));
        assert_eq!(root_of(r"C:\").as_deref(), Some(r"C:\"));
    }

    #[test]
    fn a_share_path_has_the_share_as_its_root() {
        assert_eq!(
            root_of(r"\\?\UNC\nas\media\x\y").as_deref(),
            Some(r"\\nas\media\")
        );
        assert_eq!(root_of(r"\\nas\media").as_deref(), Some(r"\\nas\media\"));
    }

    #[test]
    fn a_path_without_a_drive_or_share_has_no_root() {
        assert_eq!(root_of(r"\\nas"), None);
        assert_eq!(root_of(r"relative\x"), None);
        assert_eq!(root_of(r"1:\x"), None);
    }

    #[test]
    fn a_label_names_the_volume_and_its_root_is_the_fallback() {
        assert_eq!(name(r"D:\", "Backups"), "Backups");
        assert_eq!(name(r"D:\", ""), "D:");
        assert_eq!(name(r"C:\mnt\data\", ""), r"C:\mnt\data");
        assert_eq!(name(r"\\nas\media\", ""), r"\\nas\media");
    }
}
