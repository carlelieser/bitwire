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
    let mut is_after_scheme = false;
    while let Some((token, is_after_comma)) = cursor.next_token() {
        let after = cursor.after_token();
        let is_token68 = is_after_scheme && !is_after_comma;
        is_after_scheme = false;
        match (after, challenges.last_mut()) {
            (After::Value(value), Some(challenge)) => {
                challenge.params.push((token.to_ascii_lowercase(), value));
            }
            (After::Value(_), None) => return challenges,
            (After::Nothing, _) if !is_token68 => {
                challenges.push(Challenge {
                    scheme: token.to_ascii_lowercase(),
                    params: Vec::new(),
                });
                is_after_scheme = true;
            }
            (After::Nothing | After::Padding, _) => {}
        }
    }
    challenges
}

/// What follows a token: `=` and a value, so it named a parameter; the
/// `=` that end a `token68`; or neither, so it is a scheme or a `token68`.
enum After {
    Value(String),
    Padding,
    Nothing,
}

/// Walks a header line: tokens, `=`, and quoted strings, skipping the
/// spaces and commas between them.
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    /// The next token, after spaces and commas, and whether a comma came
    /// before it; `None` at the end or at anything that cannot start one.
    fn next_token(&mut self) -> Option<(&'a str, bool)> {
        let start = self.rest.trim_start_matches([' ', '\t', ',']);
        let is_after_comma = self.rest[..self.rest.len() - start.len()].contains(',');
        let end = start
            .find(|letter: char| !is_tchar(letter))
            .unwrap_or(start.len());
        let (token, rest) = start.split_at(end);
        self.rest = rest;
        (!token.is_empty()).then_some((token, is_after_comma))
    }

    fn after_token(&mut self) -> After {
        let after = self.rest.trim_start_matches([' ', '\t']);
        let Some(value) = after.strip_prefix('=') else {
            return After::Nothing;
        };
        let value = value.trim_start_matches([' ', '\t']);
        if let Some(quoted) = value.strip_prefix('"') {
            let (text, rest) = unquote(quoted);
            self.rest = rest;
            return After::Value(text);
        }
        let end = value
            .find(|letter: char| !is_tchar(letter))
            .unwrap_or(value.len());
        if end == 0 {
            self.rest = value.trim_start_matches('=');
            return After::Padding;
        }
        self.rest = &value[end..];
        After::Value(value[..end].to_owned())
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
        for line in ["Negotiate abc==, Basic realm=x", "Negotiate abc, Basic realm=x"] {
            let challenges = parse(line);

            let schemes: Vec<&str> = challenges
                .iter()
                .map(|challenge| challenge.scheme.as_str())
                .collect();
            assert_eq!(schemes, ["negotiate", "basic"], "{line}");
            assert_eq!(challenges[1].param("realm"), Some("x"));
        }
    }
}
