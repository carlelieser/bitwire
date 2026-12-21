//! What the system clipboard code lets out (FEATURES F-1.2): text no longer
//! than a few links, and nothing the copying app marked as private. Each
//! system's code checks the marks before it reads and the size before it
//! copies the text.

/// The most text the monitor takes, in UTF-8 bytes; a longer text is not a few links.
pub const MAX_BYTES: usize = 64 * 1024;

/// The formats by which an app says what it copied is private, such as a
/// password: macOS (nspasteboard.org), Linux (KDE's password manager hint),
/// and Windows.
const PRIVATE_MARKS: [&str; 4] = [
    "org.nspasteboard.ConcealedType",
    "org.nspasteboard.TransientType",
    "x-kde-passwordManagerHint",
    "ExcludeClipboardContentFromMonitorProcessing",
];

/// What a look at the clipboard let out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Copied {
    Text(String),
    /// Nothing was read, or nothing that may leave.
    Skipped(Skip),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// No text, or text that is not one.
    NoText,
    /// The copying app marked it private.
    Private,
    TooLong,
    /// The system or the person refused the read.
    Refused,
}

/// Whether any of the clipboard's formats marks its content private.
pub fn is_private<'a>(formats: impl IntoIterator<Item = &'a str>) -> bool {
    formats.into_iter().any(|format| PRIVATE_MARKS.contains(&format))
}

/// Windows' `CanIncludeInClipboardHistory` format: a value of 0 keeps the
/// content out of the clipboard history, and so out of the monitor too.
pub fn is_kept_from_history(value: Option<u32>) -> bool {
    value == Some(0)
}

/// UTF-8 text read with a limit of [`MAX_BYTES`] + 1, so a longer text shows.
pub fn admit_utf8(bytes: Vec<u8>) -> Copied {
    if bytes.len() > MAX_BYTES {
        return Copied::Skipped(Skip::TooLong);
    }
    String::from_utf8(bytes).map_or(Copied::Skipped(Skip::NoText), Copied::Text)
}

/// UTF-16 text in a buffer of the system's that may or may not end in a NUL:
/// only `units` are read, and the text ends at the first NUL among them.
pub fn admit_utf16(units: &[u16]) -> Copied {
    let length = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    // Each unit is at least one byte of UTF-8.
    if length > MAX_BYTES {
        return Copied::Skipped(Skip::TooLong);
    }
    match String::from_utf16(&units[..length]) {
        Ok(text) if text.len() > MAX_BYTES => Copied::Skipped(Skip::TooLong),
        Ok(text) => Copied::Text(text),
        Err(_) => Copied::Skipped(Skip::NoText),
    }
}
