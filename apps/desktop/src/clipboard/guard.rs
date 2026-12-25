//! What the system clipboard code lets out: text no longer than a few links,
//! and nothing the copying app marked as private.

/// A longer text is not a few links.
pub const MAX_BYTES: usize = 64 * 1024;

/// macOS (nspasteboard.org), Linux (KDE's password manager hint), and Windows.
const PRIVATE_MARKS: [&str; 4] = [
    "org.nspasteboard.ConcealedType",
    "org.nspasteboard.TransientType",
    "x-kde-passwordManagerHint",
    "ExcludeClipboardContentFromMonitorProcessing",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Copied {
    Text(String),
    Skipped(Skip),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    NoText,
    Private,
    TooLong,
    /// The system or the person refused the read.
    Refused,
}

pub fn is_private<'a>(formats: impl IntoIterator<Item = &'a str>) -> bool {
    formats.into_iter().any(|format| PRIVATE_MARKS.contains(&format))
}

/// Windows' `CanIncludeInClipboardHistory`: a `DWORD` of 0 keeps the content out
/// of the clipboard history, and so out of the monitor too.
pub fn is_kept_from_history(data: Option<&[u8]>) -> bool {
    let value = data
        .and_then(|bytes| bytes.first_chunk::<4>())
        .map(|word| u32::from_le_bytes(*word));
    value == Some(0)
}

/// Read with a limit of [`MAX_BYTES`] + 1, so a longer text shows.
pub fn admit_utf8(bytes: Vec<u8>) -> Copied {
    if bytes.len() > MAX_BYTES {
        return Copied::Skipped(Skip::TooLong);
    }
    String::from_utf8(bytes).map_or(Copied::Skipped(Skip::NoText), Copied::Text)
}

/// Windows' `CF_UNICODETEXT`; only as many units as can make an admitted text are read.
pub fn admit_utf16_bytes(bytes: &[u8]) -> Copied {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .take(MAX_BYTES + 1)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    admit_utf16(&units)
}

/// The buffer may or may not end in a NUL; the text ends at the first one.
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
