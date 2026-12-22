//! Reading one setting's JSON value, without its key.

use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::Duration;

use bw_core::category::CategoryRefusal;
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::limit_rules::{LimitField, LimitRefusal, LimitRule, MAX_PRESETS, checked_rate};
use bw_core::retention::RetentionRule;
use bw_core::units::{parse_duration, parse_size};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The reason a value is refused, without the key.
pub(crate) type Reason = String;

/// Why a value is refused: a reason, a speed limit's broken rule, or a
/// category's place and reason.
pub(crate) enum Refusal {
    Reason(Reason),
    Limit(LimitRefusal),
    Category(CategoryRefusal),
    Retention(RetentionRule),
}

impl From<RetentionRule> for Refusal {
    fn from(rule: RetentionRule) -> Self {
        Self::Retention(rule)
    }
}

impl From<Reason> for Refusal {
    fn from(reason: Reason) -> Self {
        Self::Reason(reason)
    }
}

impl From<&str> for Refusal {
    fn from(reason: &str) -> Self {
        Self::Reason(reason.to_owned())
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reason(reason) => formatter.write_str(reason),
            Self::Limit(refusal) => write!(formatter, "{refusal}"),
            Self::Category(refusal) => write!(formatter, "{refusal}"),
            Self::Retention(rule) => write!(formatter, "{rule}"),
        }
    }
}

pub(super) fn count<T>(value: &Value, range: &RangeInclusive<T>) -> Result<T, Reason>
where
    T: TryFrom<u64> + PartialOrd + std::fmt::Debug,
{
    let out_of_range = || format!("must be from {:?} to {:?}", range.start(), range.end());
    let number = value.as_u64().ok_or_else(|| match value {
        Value::Number(_) => out_of_range(),
        _ => "must be a whole number".to_owned(),
    })?;
    let number = T::try_from(number).map_err(|_| out_of_range())?;
    within(number, range)
}

pub(super) fn size(value: &Value, range: &RangeInclusive<u64>) -> Result<u64, Reason> {
    let text = value.as_str().ok_or("must be text such as \"1MiB\"")?;
    within(parse_size(text).ok_or("is not a size")?, range)
}

/// A limit per second such as `"5MB"`; `null` or `"unlimited"` is none.
pub(super) fn rate(value: &Value) -> Result<Option<u64>, Refusal> {
    if value.is_null() || value.as_str() == Some(UNLIMITED) {
        return Ok(None);
    }
    limit(value, LimitField::LimitsDownload).map(Some)
}

const UNLIMITED: &str = "unlimited";

/// Limits per second, slowest first, each once.
pub(super) fn rates(value: &Value) -> Result<Vec<u64>, Refusal> {
    let field = LimitField::LimitsPresets;
    let refused = |rule| Refusal::Limit(LimitRefusal { field, rule });
    let items = value.as_array().ok_or_else(|| refused(LimitRule::NotARate))?;
    if items.len() > MAX_PRESETS {
        return Err(refused(LimitRule::too_many_presets()));
    }
    let mut kept = items
        .iter()
        .map(|item| limit(item, field))
        .collect::<Result<Vec<_>, _>>()?;
    kept.sort_unstable();
    kept.dedup();
    Ok(kept)
}

fn limit(value: &Value, field: LimitField) -> Result<u64, Refusal> {
    let not_a_rate = || {
        Refusal::Limit(LimitRefusal {
            field,
            rule: LimitRule::NotARate,
        })
    };
    let text = value.as_str().ok_or_else(not_a_rate)?;
    let bytes = parse_size(text).ok_or_else(not_a_rate)?;
    checked_rate(bytes, field).map_err(Refusal::Limit)
}

pub(super) fn duration(value: &Value, range: &RangeInclusive<Duration>) -> Result<Duration, Reason> {
    let not_a_duration = "is not a duration such as 500ms, 1s, or 5m";
    let text = value.as_str().ok_or(not_a_duration)?;
    within(parse_duration(text).ok_or(not_a_duration)?, range)
}

/// `"never"` as `None`, any other value as `read` reads it.
pub(super) fn unless_never<T>(
    value: &Value,
    read: impl Fn(&Value) -> Result<T, Reason>,
) -> Result<Option<T>, Reason> {
    if value.as_str() == Some(NEVER) {
        return Ok(None);
    }
    read(value).map(Some)
}

const NEVER: &str = "never";

pub(super) fn choice<T: DeserializeOwned>(value: &Value) -> Result<T, Reason> {
    serde_json::from_value(value.clone()).map_err(|error| error.to_string())
}

pub(super) fn hosts(value: &Value) -> Result<InsecureHosts, Reason> {
    let not_a_list = "must be a list of host names";
    let entries = value.as_array().ok_or(not_a_list)?;
    let names = entries
        .iter()
        .map(|entry| entry.as_str().ok_or(not_a_list))
        .collect::<Result<Vec<_>, _>>()?;
    InsecureHosts::parse(names).map_err(|invalid| invalid.to_string())
}

pub(super) fn folder(value: &Value) -> Result<PathBuf, Reason> {
    let folder = PathBuf::from(value.as_str().ok_or("must be text")?);
    if folder.is_absolute() {
        return Ok(folder);
    }
    Err("is not an absolute path".to_owned())
}

const MAX_EXTENSIONS: usize = 64;
const MAX_EXTENSION_LENGTH: usize = 16;

/// A list of file extensions, each written with or without its dot, in any
/// case; kept lowercase and without the dot, each once, in the order given.
pub(super) fn extensions(value: &Value) -> Result<Vec<String>, Reason> {
    let items = value.as_array().ok_or("must be a list of extensions")?;
    if items.len() > MAX_EXTENSIONS {
        return Err(format!("must have at most {MAX_EXTENSIONS} extensions"));
    }
    let mut kept: Vec<String> = Vec::new();
    for item in items {
        let text = item.as_str().ok_or("must be a list of text")?;
        let extension = text.trim().trim_start_matches('.').to_ascii_lowercase();
        if !is_extension(&extension) {
            return Err(format!("has {text:?}, which is not a file extension"));
        }
        if !kept.contains(&extension) {
            kept.push(extension);
        }
    }
    Ok(kept)
}

fn is_extension(text: &str) -> bool {
    let is_short = (1..=MAX_EXTENSION_LENGTH).contains(&text.len());
    is_short && text.chars().all(|letter| letter.is_ascii_alphanumeric())
}

fn within<T: PartialOrd + std::fmt::Debug>(value: T, range: &RangeInclusive<T>) -> Result<T, Reason> {
    if range.contains(&value) {
        return Ok(value);
    }
    Err(format!("must be from {:?} to {:?}", range.start(), range.end()))
}
