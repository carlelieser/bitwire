use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::Duration;

use bw_core::api::capture::SiteRuleView;
use bw_core::category::CategoryRefusal;
use bw_core::folder_rule::FolderRule;
use bw_core::insecure_hosts::InsecureHosts;
use bw_core::limit_rules::{LimitField, LimitRefusal, LimitRule, MAX_PRESETS, checked_rate};
use bw_core::proxy::ProxyField;
use bw_core::retention::RetentionRule;
use bw_core::setting_rules::{AllowedValues, choices};
use bw_core::text_bounds::{self, JobText};
use bw_core::units::{format_duration, format_size, parse_duration, parse_size};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub(crate) type Reason = String;

pub(crate) enum Refusal {
    Reason(Reason),
    Allowed(AllowedValues),
    Limit(LimitRefusal),
    Category(CategoryRefusal),
    Retention(RetentionRule),
    Proxy(ProxyField, Reason),
    Folder(FolderRule, Reason),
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
            Self::Allowed(allowed) => formatter.write_str(&allowed_reason(allowed)),
            Self::Limit(refusal) => write!(formatter, "{refusal}"),
            Self::Category(refusal) => write!(formatter, "{refusal}"),
            Self::Retention(rule) => write!(formatter, "{rule}"),
            Self::Proxy(_, reason) | Self::Folder(_, reason) => formatter.write_str(reason),
        }
    }
}

pub(crate) fn allowed_reason(allowed: &AllowedValues) -> String {
    let millis = |count: u64| format_duration(Duration::from_millis(count));
    match allowed {
        AllowedValues::OneOf { values } => format!("must be one of {}", values.join(", ")),
        AllowedValues::WholeNumber { min, max } => format!("must be a whole number from {min} to {max}"),
        AllowedValues::Size { min, max } => {
            format!(
                "must be a size from {} to {}",
                format_size(*min),
                format_size(*max)
            )
        }
        AllowedValues::Duration { min, max } => {
            format!("must be a duration from {} to {}", millis(*min), millis(*max))
        }
    }
}

pub(super) fn count<T>(value: &Value, range: &RangeInclusive<T>) -> Result<T, Refusal>
where
    T: TryFrom<u64> + Into<u64> + Copy + PartialOrd,
{
    let refused = || {
        let (min, max) = ((*range.start()).into(), (*range.end()).into());
        Refusal::Allowed(AllowedValues::WholeNumber { min, max })
    };
    let number = value.as_u64().and_then(|number| T::try_from(number).ok());
    number.filter(|number| range.contains(number)).ok_or_else(refused)
}

pub(super) fn size(value: &Value, range: &RangeInclusive<u64>) -> Result<u64, Refusal> {
    let refused = || {
        let (min, max) = (*range.start(), *range.end());
        Refusal::Allowed(AllowedValues::Size { min, max })
    };
    let bytes = value.as_str().and_then(parse_size);
    bytes.filter(|bytes| range.contains(bytes)).ok_or_else(refused)
}

pub(super) fn rate(value: &Value) -> Result<Option<u64>, Refusal> {
    if value.is_null() || value.as_str() == Some(UNLIMITED) {
        return Ok(None);
    }
    limit(value, LimitField::LimitsDownload).map(Some)
}

const UNLIMITED: &str = "unlimited";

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

pub(super) fn duration(value: &Value, range: &RangeInclusive<Duration>) -> Result<Duration, Refusal> {
    let refused = || {
        let millis = |duration: &Duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
        let (min, max) = (millis(range.start()), millis(range.end()));
        Refusal::Allowed(AllowedValues::Duration { min, max })
    };
    let duration = value.as_str().and_then(parse_duration);
    duration
        .filter(|duration| range.contains(duration))
        .ok_or_else(refused)
}

/// A refusal says `never` is allowed too, so it is worded rather than
/// typed.
pub(super) fn unless_never<T>(
    value: &Value,
    read: impl Fn(&Value) -> Result<T, Refusal>,
) -> Result<Option<T>, Refusal> {
    if value.as_str() == Some(NEVER) {
        return Ok(None);
    }
    read(value).map(Some).map_err(|refusal| match refusal {
        Refusal::Allowed(allowed) => Refusal::Reason(format!(
            "must be {NEVER} or {}",
            allowed_reason(&allowed).trim_start_matches("must be ")
        )),
        other => other,
    })
}

const NEVER: &str = "never";

pub(super) fn choice<T: DeserializeOwned + JsonSchema>(value: &Value) -> Result<T, Refusal> {
    serde_json::from_value(value.clone()).map_err(|_| {
        Refusal::Allowed(AllowedValues::OneOf {
            values: choices::<T>(),
        })
    })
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

pub(super) fn folder(value: &Value) -> Result<PathBuf, Refusal> {
    let text = value.as_str().ok_or("must be text")?;
    text_bounds::check(JobText::Directory, text)
        .map_err(|refusal| format!("may hold at most {} KiB", refusal.max_bytes() / 1024))?;
    let folder = PathBuf::from(text);
    if folder.is_absolute() {
        return Ok(folder);
    }
    Err(Refusal::Folder(
        FolderRule::NotAbsolute,
        "is not an absolute path".to_owned(),
    ))
}

const MAX_EXTENSIONS: usize = 64;
const MAX_EXTENSION_LENGTH: usize = 16;

pub(super) fn extensions(value: &Value) -> Result<Vec<String>, Reason> {
    let items = value.as_array().ok_or("must be a list of extensions")?;
    if items.len() > MAX_EXTENSIONS {
        return Err(format!("must have at most {MAX_EXTENSIONS} extensions"));
    }
    let mut kept: Vec<String> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let text = item.as_str().ok_or("must be a list of text")?;
        let extension = text.trim().trim_start_matches('.').to_ascii_lowercase();
        if !is_extension(&extension) {
            // By its place, from 1: what it holds is the person's.
            return Err(format!("has entry {}, which is not a file extension", index + 1));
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

const MAX_SITE_BYTES: usize = bw_core::text_bounds::MAX_HOST_BYTES;

/// A site listed twice keeps its last rule, at the place the first held.
pub(super) fn site_rules(value: &Value) -> Result<Vec<SiteRuleView>, Refusal> {
    let entries = value.as_array().ok_or("must be a list of site rules")?;
    let mut kept: Vec<SiteRuleView> = Vec::new();
    for entry in entries {
        let rule: SiteRuleView = serde_json::from_value(entry.clone())
            .map_err(|_| Refusal::Reason("must be a site and a rule of always or never".to_owned()))?;
        if rule.site.is_empty() || rule.site.len() > MAX_SITE_BYTES {
            return Err(Refusal::Reason(format!(
                "a site may hold at most {MAX_SITE_BYTES} bytes"
            )));
        }
        match kept.iter_mut().find(|held| held.site == rule.site) {
            Some(slot) => *slot = rule,
            None => kept.push(rule),
        }
    }
    Ok(kept)
}
