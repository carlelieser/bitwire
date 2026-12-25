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
