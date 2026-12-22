//! A Windows command line from a program and its arguments, as
//! `CommandLineToArgvW` and the C runtime split it again
//! (<https://learn.microsoft.com/en-us/cpp/c-language/parsing-c-command-line-arguments>):
//! the program in quotes, read without escapes; each argument as it is
//! unless it is empty or holds a space, a tab, a line break, or a quote,
//! else in quotes, with a quote escaped by a backslash and the
//! backslashes before a quote, or before the closing one, doubled.

use std::io;

const QUOTE: u16 = b'"' as u16;
const BACKSLASH: u16 = b'\\' as u16;
const SPACE: u16 = b' ' as u16;
/// What makes an argument need quotes: a space, a tab, a line feed, a
/// vertical tab, and a quote.
const SPLITS: [u16; 5] = [b' ' as u16, b'\t' as u16, b'\n' as u16, 0x0B, QUOTE];

/// The command line, without its closing NUL. A NUL anywhere, or a quote
/// in the program, which a file name never holds, cannot be written.
pub(super) fn command_line(program: &[u16], arguments: &[&[u16]]) -> io::Result<Vec<u16>> {
    let has_nul = std::iter::once(program)
        .chain(arguments.iter().copied())
        .any(|text| text.contains(&0));
    if has_nul || program.contains(&QUOTE) {
        let reason = "a command line holds no NUL, and a program no quote";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, reason));
    }
    let mut line = vec![QUOTE];
    line.extend_from_slice(program);
    line.push(QUOTE);
    for argument in arguments {
        line.push(SPACE);
        quote(argument, &mut line);
    }
    Ok(line)
}

fn quote(argument: &[u16], line: &mut Vec<u16>) {
    let is_plain = !argument.is_empty() && !argument.iter().any(|unit| SPLITS.contains(unit));
    if is_plain {
        line.extend_from_slice(argument);
        return;
    }
    line.push(QUOTE);
    let mut backslashes = 0;
    for &unit in argument {
        match unit {
            BACKSLASH => backslashes += 1,
            QUOTE => {
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2 + 1));
                line.push(QUOTE);
                backslashes = 0;
            }
            _ => {
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
                line.push(unit);
                backslashes = 0;
            }
        }
    }
    line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2));
    line.push(QUOTE);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn line(program: &str, arguments: &[&str]) -> io::Result<String> {
        let arguments: Vec<Vec<u16>> = arguments.iter().map(|argument| wide(argument)).collect();
        let arguments: Vec<&[u16]> = arguments.iter().map(Vec::as_slice).collect();
        let line = command_line(&wide(program), &arguments)?;
        Ok(String::from_utf16(&line).expect("UTF-16"))
    }

    /// Each argument and how it is written, by the documented rules.
    const QUOTED: [(&str, &str); 11] = [
        ("plain", "plain"),
        ("", r#""""#),
        ("a b", r#""a b""#),
        ("a\tb", "\"a\tb\""),
        ("a\nb", "\"a\nb\""),
        (r"C:\data", r"C:\data"),
        (r"C:\Program Files\Bitwire\", r#""C:\Program Files\Bitwire\\""#),
        (r#"say "hi""#, r#""say \"hi\"""#),
        (r#"a\"b"#, r#""a\\\"b""#),
        (r#"a\\"b"#, r#""a\\\\\"b""#),
        (r"a\\b c", r#""a\\b c""#),
    ];

    #[test]
    fn each_argument_is_written_as_the_c_runtime_reads_it_back() {
        for (argument, written) in QUOTED {
            let expected = format!(r#""bitwired.exe" {written}"#);
            assert_eq!(
                line("bitwired.exe", &[argument]).expect("a line"),
                expected,
                "{argument:?}"
            );
        }
    }

    #[test]
    fn the_program_is_quoted_and_the_arguments_follow_in_order() {
        let written = line(
            r"C:\Program Files\Bitwire\bitwired.exe",
            &["--data-dir", r"C:\d d"],
        );

        let expected = r#""C:\Program Files\Bitwire\bitwired.exe" --data-dir "C:\d d""#;
        assert_eq!(written.expect("a line"), expected);
    }

    #[test]
    fn a_nul_or_a_quoted_program_cannot_be_written() {
        let refused = [line("a\"b.exe", &[]), line("bitwired.exe", &["a\0b"])];

        for refused in refused {
            let kind = refused.map_err(|error| error.kind());
            assert_eq!(kind, Err(io::ErrorKind::InvalidInput));
        }
    }
}
