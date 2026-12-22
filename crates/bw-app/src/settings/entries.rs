//! The entries of the file, variable, and flag layers, read from what each
//! holds, and the refusal of one of their values.

use std::ffi::OsString;

use bw_core::api::settings::variable_of;
use serde_json::Value;

use super::keys::{KEYS, Key, Kind, key};
use super::layers::{ConfigFile, Entry, Origin};
use super::parse::{Reason, Refusal};
use crate::AppError;

pub(super) fn refused(origin: &Origin, name: &str, reason: &str) -> AppError {
    in_layer(origin, &format!("{name} {reason}"))
}

/// A layer's refused value; a category's refusal names the key in its
/// path already.
pub(super) fn refused_entry(entry: &Entry, refusal: &Refusal) -> AppError {
    match refusal {
        Refusal::Category(refusal) => in_layer(&entry.origin, &refusal.to_string()),
        refusal => refused(&entry.origin, entry.key.name, &refusal.to_string()),
    }
}

fn in_layer(origin: &Origin, message: &str) -> AppError {
    let message = format!("{origin}: {message}");
    match origin {
        Origin::Policy(_) => AppError::InvalidPolicy(message),
        _ => AppError::InvalidInput(message),
    }
}

pub(super) fn from_file(file: ConfigFile) -> Result<Vec<Entry>, AppError> {
    let origin = Origin::File(file.path);
    file.values
        .into_iter()
        .map(|(name, value)| {
            let key = key(&name).ok_or_else(|| refused(&origin, &name, "is not a setting"))?;
            let origin = origin.clone();
            Ok(Entry { key, value, origin })
        })
        .collect()
}

/// `BITWIRE_` and the key in capitals with `_` for `.`:
/// `BITWIRE_CONNECTIONS_PER_JOB`.
fn variable(key: &Key) -> String {
    variable_of(key.name)
}

pub(super) fn from_environment(variables: Vec<(String, OsString)>) -> Result<Vec<Entry>, AppError> {
    let named = variables.into_iter().filter_map(|(name, text)| {
        let key = KEYS.iter().find(|key| variable(key) == name)?;
        Some((key, text, Origin::Environment(name)))
    });
    named
        .map(|(key, text, origin)| {
            let text = text
                .to_str()
                .ok_or_else(|| refused(&origin, key.name, "is not valid UTF-8"))?;
            from_text(key, text, origin)
        })
        .collect()
}

pub(super) fn from_flags(flags: Vec<(String, String)>) -> Result<Vec<Entry>, AppError> {
    flags
        .into_iter()
        .map(|(name, text)| {
            let key = key(&name).ok_or_else(|| refused(&Origin::Flag, &name, "is not a setting"))?;
            from_text(key, &text, Origin::Flag)
        })
        .collect()
}

pub(super) fn from_text(key: &'static Key, text: &str, origin: Origin) -> Result<Entry, AppError> {
    let value = typed(key.kind, text).map_err(|reason| refused(&origin, key.name, &reason))?;
    Ok(Entry { key, value, origin })
}

fn typed(kind: Kind, text: &str) -> Result<Value, Reason> {
    match kind {
        Kind::Number => text
            .parse::<u64>()
            .map(Value::from)
            .map_err(|_| "must be a whole number".to_owned()),
        Kind::Switch => text
            .parse::<bool>()
            .map(Value::Bool)
            .map_err(|_| "must be true or false".to_owned()),
        Kind::Text => Ok(Value::String(text.to_owned())),
        Kind::List => Ok(list(text)),
        Kind::Json => serde_json::from_str(text).map_err(|_| "must be JSON".to_owned()),
    }
}

/// `a, b` as `["a", "b"]`; blank text is the empty list.
fn list(text: &str) -> Value {
    if text.trim().is_empty() {
        return Value::Array(Vec::new());
    }
    text.split(',').map(|item| Value::from(item.trim())).collect()
}
