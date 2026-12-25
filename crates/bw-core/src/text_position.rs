//! Where in a settings file something is, as a refusal names it in place
//! of quoting the file (A-123, A-150).

/// The line and column, from 1, of the byte `at` of `text`; the column
/// counts characters.
pub fn line_and_column(text: &str, at: usize) -> (usize, usize) {
    let before = text.get(..at).unwrap_or(text);
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let line = before.matches('\n').count() + 1;
    (line, before[line_start..].chars().count() + 1)
}

/// Why a file that TOML must be written in UTF-8 is not TOML.
pub const NOT_UTF8: &str = "not UTF-8";

/// `bytes` as text, or the line and column, from 1, of the first byte that
/// is not UTF-8 (#457): where a refusal says it stopped, quoting none of
/// the file.
pub fn utf8_or_position(bytes: &[u8]) -> Result<&str, (usize, usize)> {
    std::str::from_utf8(bytes).map_err(|error| {
        let before = std::str::from_utf8(&bytes[..error.valid_up_to()])
            .expect("the bytes before the first bad one are UTF-8");
        line_and_column(before, before.len())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_bad_byte_is_told_by_its_line_and_column() {
        assert_eq!(utf8_or_position(b"a = 1\n\xff"), Err((2, 1)));
        assert_eq!(utf8_or_position(b"\xc3\xa9 = \xc3\xa9\xff"), Err((1, 6)));
        assert_eq!(utf8_or_position(b"a = 1"), Ok("a = 1"));
    }
}
