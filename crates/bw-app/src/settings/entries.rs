use std::ffi::OsString;

use bw_core::api::settings::{KindRefusal, variable_of};

use super::keys::{KEYS, Key, key};
use super::layers::{ConfigFile, Entry, Origin};
use super::parse::Refusal;
use crate::AppError;
use crate::error::ConfigRefusal;

pub(super) fn refused(origin: &Origin, name: &str, reason: &str) -> AppError {
    in_layer(origin, &format!("{name} {reason}"))
}

/// A category's refusal names the key in its path already.
pub(super) fn refused_entry(entry: &Entry, refusal: &Refusal) -> AppError {
    match refusal {
        Refusal::Category(refusal) => in_layer(&entry.origin, &refusal.to_string()),
        refusal => refused(&entry.origin, entry.key.name, &refusal.to_string()),
    }
}

/// One in `config.toml` names where in the file, not the file, which the
/// engine names in each line's form.
fn in_layer(origin: &Origin, message: &str) -> AppError {
    match origin {
        Origin::Policy(_) => AppError::InvalidPolicy(format!("{origin}: {message}")),
        Origin::File { at, .. } => AppError::InvalidConfigFile(ConfigRefusal {
            at: *at,
            message: message.to_owned(),
        }),
        Origin::Environment(_) | Origin::Flag => AppError::InvalidInput(format!("{origin}: {message}")),
    }
}

pub(super) fn from_file(file: ConfigFile) -> Result<Vec<Entry>, AppError> {
    let ConfigFile {
        path,
        values,
        positions,
        ..
    } = file;
    values
        .into_iter()
        .map(|(name, value)| {
            let origin = Origin::File {
                path: path.clone(),
                at: positions.get(&name).copied(),
            };
            let key = key(&name).ok_or_else(|| refused(&origin, &name, "is not a setting"))?;
            Ok(Entry { key, value, origin })
        })
        .collect()
}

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
    let value = key
        .kind
        .value_of(text)
        .map_err(|refusal| refused(&origin, key.name, kind_reason(refusal)))?;
    Ok(Entry { key, value, origin })
}

fn kind_reason(refusal: KindRefusal) -> &'static str {
    match refusal {
        KindRefusal::NotAWholeNumber => "must be a whole number",
        KindRefusal::NotASwitch => "must be true or false",
        KindRefusal::NotJson => "must be JSON",
    }
}
