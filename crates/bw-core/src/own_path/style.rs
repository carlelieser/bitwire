//! How each platform writes and compares paths, and where the home
//! folder is in one, by whole names (A-123 R4).

/// How a platform writes and compares paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// `\` or `/` between names, any case alike, `%USERPROFILE%` for home.
    Windows,
    /// `/` between names, any case alike, as its default volumes are.
    MacOs,
    /// `/` between names, each case its own.
    Linux,
}

impl Style {
    /// This platform's.
    pub const HOST: Self = if cfg!(windows) {
        Self::Windows
    } else if cfg!(target_os = "macos") {
        Self::MacOs
    } else {
        Self::Linux
    };

    pub(super) fn mark(self) -> &'static str {
        match self {
            Self::Windows => "%USERPROFILE%",
            Self::MacOs | Self::Linux => "~",
        }
    }

    fn separator(self) -> char {
        match self {
            Self::Windows => '\\',
            Self::MacOs | Self::Linux => '/',
        }
    }

    fn is_separator(self, character: char) -> bool {
        character == '/' || (self == Self::Windows && character == '\\')
    }

    fn same(self, one: &str, other: &str) -> bool {
        match self {
            Self::Linux => one == other,
            Self::Windows | Self::MacOs => one.to_lowercase() == other.to_lowercase(),
        }
    }

    /// The path's root and its names; a drive such as `C:` is its first name.
    fn parts(self, path: &str) -> (Root, Vec<&str>) {
        let leading = path
            .chars()
            .take_while(|&character| self.is_separator(character))
            .count();
        let root = match leading {
            0 => Root::Relative,
            1 => Root::Rooted,
            _ if self == Self::Windows => Root::Unc,
            _ => Root::Rooted,
        };
        let names = path
            .split(|character| self.is_separator(character))
            .filter(|name| !name.is_empty() && *name != ".")
            .collect();
        (root, names)
    }
}

/// What a path starts from, before its names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Root {
    /// No separator: relative, or a Windows drive such as `C:`.
    Relative,
    /// One separator.
    Rooted,
    /// Two, on Windows: `\\server\share`.
    Unc,
}

/// `path` with `home` written as the home mark, as `style` compares and
/// writes paths, matched by whole names; none when `path` is not in `home`
/// or `home` names no folder.
pub fn in_home(path: &str, home: &str, style: Style) -> Option<String> {
    let (root, names) = style.parts(path);
    let (home_root, home_names) = style.parts(home);
    let is_shorter = names.len() < home_names.len();
    if home_names.is_empty() || root != home_root || is_shorter {
        return None;
    }
    let is_under = names
        .iter()
        .zip(&home_names)
        .all(|(name, home)| style.same(name, home));
    if !is_under {
        return None;
    }
    let mut shown = style.mark().to_owned();
    for name in &names[home_names.len()..] {
        shown.push(style.separator());
        shown.push_str(name);
    }
    Some(shown)
}
