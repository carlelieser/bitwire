//! A header is `Name: value`, split at its first colon. The names with
//! their own options are refused here, in the command's own words; the
//! engine refuses the rest.

use serde_json::{Value, json};

use crate::failure::Failure;

/// The header names Bitwire sets with an option of its own.
const OWNED: [(&str, &str); 3] = [
    ("cookie", "has its own option"),
    ("user-agent", "is set with --user"),
    ("referer", "has its own option"),
];

/// The `headers` option, in the order given.
pub fn options(texts: &[String]) -> Result<Vec<Value>, Failure> {
    let headers = texts
        .iter()
        .map(String::as_str)
        .map(one)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(headers
        .into_iter()
        .map(|(name, value)| json!({ "name": name, "value": value }))
        .collect())
}

fn one(text: &str) -> Result<(String, String), Failure> {
    let (name, value) = text.split_once(':').ok_or_else(without_format)?;
    let name = name.trim();
    if name.is_empty() {
        return Err(without_format());
    }
    let lowercase = name.to_ascii_lowercase();
    if let Some((_, reason)) = OWNED.iter().find(|(own, _)| *own == lowercase) {
        return Err(Failure::refused(format!("--header {name} {reason}")));
    }
    Ok((name.to_owned(), value.trim().to_owned()))
}

fn without_format() -> Failure {
    Failure::refused("--header takes a name and a value, as 'Name: value'")
}
