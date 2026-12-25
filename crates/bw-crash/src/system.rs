//! The system's version, read from the system's own record of it.

/// The longest version a report holds.
const MAX_LEN: usize = 64;

/// Such as `15.2` (macOS), `10.0.22631` (Windows), or `ubuntu 24.04`
/// (os-release's `ID` and `VERSION_ID`); none when it cannot be read, or
/// holds anything but letters, digits, spaces, dots, dashes, and underscores.
pub(crate) fn os_version() -> Option<String> {
    read().filter(|version| is_plain(version))
}

fn is_plain(version: &str) -> bool {
    let is_allowed = |character: char| character.is_ascii_alphanumeric() || " ._-".contains(character);
    !version.is_empty() && version.len() <= MAX_LEN && version.chars().all(is_allowed)
}

#[cfg(target_os = "macos")]
fn read() -> Option<String> {
    let record = plist::Value::from_file("/System/Library/CoreServices/SystemVersion.plist").ok()?;
    let version = record.as_dictionary()?.get("ProductVersion")?.as_string()?;
    Some(version.to_owned())
}

#[cfg(windows)]
fn read() -> Option<String> {
    let key = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let major = key.get_u32("CurrentMajorVersionNumber").ok()?;
    let minor = key.get_u32("CurrentMinorVersionNumber").ok()?;
    let build = key.get_string("CurrentBuildNumber").ok()?;
    Some(format!("{major}.{minor}.{build}"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read() -> Option<String> {
    let text = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    let id = field(&text, "ID")?;
    Some(match field(&text, "VERSION_ID") {
        Some(version) => format!("{id} {version}"),
        None => id,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn field(text: &str, name: &str) -> Option<String> {
    let value = text
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))?;
    Some(value.trim().trim_matches(['"', '\'']).to_owned())
}

#[cfg(not(any(unix, windows)))]
fn read() -> Option<String> {
    None
}
