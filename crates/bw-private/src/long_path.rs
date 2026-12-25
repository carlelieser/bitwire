//! Windows long paths: the Win32 calls this crate makes reach past 260
//! characters only with the `\\?\` prefix, which also turns off the
//! system's own clean-up of the path, so that clean-up is done here first.
//! Pure, on Windows path text, so it is tested on every system.

/// A path the prefix cannot be given to: one with no drive or share. The
/// caller makes a path absolute first, as the folder it is relative to is
/// the process's, not this function's to know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotAbsolute(pub String);

impl std::fmt::Display for NotAbsolute {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} is not a full path with a drive or a share", self.0)
    }
}

impl std::error::Error for NotAbsolute {}

const VERBATIM: &str = r"\\?\";
const DEVICE: &str = r"\\.\";

/// `path` with `\\?\` (a drive) or `\\?\UNC\` (a share), its separators
/// made `\`, empty and `.` parts dropped and `..` taken back, never above
/// the drive or the share. A path already prefixed, or a device path, is
/// left alone; a relative one is refused.
pub fn verbatim(path: &str) -> Result<String, NotAbsolute> {
    if path.starts_with(VERBATIM) || path.starts_with(DEVICE) {
        return Ok(path.to_owned());
    }
    let refused = || NotAbsolute(path.to_owned());
    let text = path.replace('/', r"\");
    if let Some(share) = text.strip_prefix(r"\\") {
        let mut parts = share.splitn(3, '\\');
        let server = parts.next().filter(|part| !part.is_empty()).ok_or_else(refused)?;
        let name = parts.next().filter(|part| !part.is_empty()).ok_or_else(refused)?;
        let root = format!(r"{VERBATIM}UNC\{server}\{name}");
        return Ok(resolved(parts.next().unwrap_or(""))
            .iter()
            .fold(root, |path, part| format!(r"{path}\{part}")));
    }
    match text.as_bytes() {
        [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic() => {
            let rest = resolved(&text[3..]).join(r"\");
            Ok(format!(r"{VERBATIM}{}\{rest}", &text[..2]))
        }
        _ => Err(refused()),
    }
}

fn resolved(rest: &str) -> Vec<&str> {
    let mut kept = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                kept.pop();
            }
            name => kept.push(name),
        }
    }
    kept
}
