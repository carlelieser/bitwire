//! Reading `WWW-Authenticate` (RFC 9110 §11.6.1): a list of challenges,
//! each a scheme and its parameters, over one or more header lines.

use http::HeaderMap;
use http::header::WWW_AUTHENTICATE;

/// One challenge; names are in lower case, values unquoted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Challenge {
    pub scheme: String,
    pub params: Vec<(String, String)>,
}

impl Challenge {
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Every challenge in the response's `WWW-Authenticate` lines, in order;
/// a line that is not text is skipped.
pub(crate) fn read(headers: &HeaderMap) -> Vec<Challenge> {
    headers
        .get_all(WWW_AUTHENTICATE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(parse)
        .collect()
}

fn parse(line: &str) -> Vec<Challenge> {
    let mut cursor = Cursor { rest: line };
    let mut challenges: Vec<Challenge> = Vec::new();
    while let Some(token) = cursor.next_token() {
        let Some(value) = cursor.value() else {
            challenges.push(Challenge {
                scheme: token.to_ascii_lowercase(),
                params: Vec::new(),
            });
            cursor.skip_token68();
            continue;
        };
        let Some(challenge) = challenges.last_mut() else {
            return challenges;
        };
        challenge.params.push((token.to_ascii_lowercase(), value));
    }
    challenges
}

/// Walks a header line: tokens, `=`, quoted strings, and `token68`s,
/// skipping the spaces and commas between them.
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    /// The next token, after spaces and commas; `None` at the end or at
    /// anything that cannot start one.
    fn next_token(&mut self) -> Option<&'a str> {
        let start = self.rest.trim_start_matches([' ', '\t', ',']);
        let end = start
            .find(|letter: char| !is_tchar(letter))
            .unwrap_or(start.len());
        let (token, rest) = start.split_at(end);
        self.rest = rest;
        (!token.is_empty()).then_some(token)
    }

    /// The value after `=` when the token just read names a parameter;
    /// otherwise `None`, and nothing is read.
    fn value(&mut self) -> Option<String> {
        let after = self.rest.trim_start_matches([' ', '\t']).strip_prefix('=')?;
        let value = after.trim_start_matches([' ', '\t']);
        if let Some(quoted) = value.strip_prefix('"') {
            let (text, rest) = unquote(quoted);
            self.rest = rest;
            return Some(text);
        }
        let end = value
            .find(|letter: char| !is_tchar(letter))
            .unwrap_or(value.len());
        if end == 0 {
            return None;
        }
        self.rest = &value[end..];
        Some(value[..end].to_owned())
    }

    /// Skips the `token68` of RFC 9110 §11.2 that may follow a scheme: its
    /// letters, then any `=`, then the end of the line or a comma.
    fn skip_token68(&mut self) {
        let start = self.rest.trim_start_matches([' ', '\t']);
        let body = start.trim_start_matches(is_token68);
        if body.len() == start.len() {
            return;
        }
        let after = body.trim_start_matches('=').trim_start_matches([' ', '\t']);
        if after.is_empty() || after.starts_with(',') {
            self.rest = after;
        }
    }
}

/// A quoted string's text up to its closing quote, with `\` escapes
/// undone, and what follows it.
fn unquote(quoted: &str) -> (String, &str) {
    let mut text = String::new();
    let mut letters = quoted.char_indices();
    while let Some((index, letter)) = letters.next() {
        match letter {
            '"' => return (text, &quoted[index + 1..]),
            '\\' => text.extend(letters.next().map(|(_, escaped)| escaped)),
            _ => text.push(letter),
        }
    }
    (text, "")
}

/// A `tchar` of RFC 9110 §5.6.2.
fn is_tchar(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(letter)
}

/// A letter of a `token68` before its `=` padding (RFC 9110 §11.2).
fn is_token68(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || "-._~+/".contains(letter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(challenge: &Challenge) -> Vec<(&str, &str)> {
        challenge
            .params
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect()
    }

    #[test]
    fn several_challenges_on_one_line_part_at_each_scheme() {
        let line = r#"Digest realm="a, \"b\"", nonce=abc, qop="auth,auth-int", Basic realm="x", Bearer"#;

        let challenges = parse(line);

        let schemes: Vec<&str> = challenges
            .iter()
            .map(|challenge| challenge.scheme.as_str())
            .collect();
        assert_eq!(schemes, ["digest", "basic", "bearer"]);
        assert_eq!(
            params(&challenges[0]),
            [("realm", "a, \"b\""), ("nonce", "abc"), ("qop", "auth,auth-int")]
        );
        assert_eq!(params(&challenges[1]), [("realm", "x")]);
    }

    #[test]
    fn a_token68_is_not_read_as_a_parameter() {
        let lines = [
            "Negotiate abc==, Basic realm=x",
            "Negotiate abc, Basic realm=x",
            "Negotiate YII/ab+c9==, Basic realm=x",
            "Negotiate a/b, Basic realm=x",
        ];
        for line in lines {
            let challenges = parse(line);

            let schemes: Vec<&str> = challenges
                .iter()
                .map(|challenge| challenge.scheme.as_str())
                .collect();
            assert_eq!(schemes, ["negotiate", "basic"], "{line}");
            assert_eq!(challenges[1].param("realm"), Some("x"));
        }
    }

    #[test]
    fn challenges_after_a_token68_are_read_with_their_parameters() {
        let line = r#"Negotiate YII/ab+c9==, Digest realm="r", nonce="n", Basic realm=x"#;

        let challenges = parse(line);

        let schemes: Vec<&str> = challenges
            .iter()
            .map(|challenge| challenge.scheme.as_str())
            .collect();
        assert_eq!(schemes, ["negotiate", "digest", "basic"]);
        assert!(challenges[0].params.is_empty());
        assert_eq!(params(&challenges[1]), [("realm", "r"), ("nonce", "n")]);
        assert_eq!(params(&challenges[2]), [("realm", "x")]);
    }
}
