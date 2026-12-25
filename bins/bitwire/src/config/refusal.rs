//! Wording a refused settings change: text of the wrong kind from its
//! `KindRefusal`, and an engine refusal from its typed data, `data.rule`,
//! `data.allowed`, `data.path`, and `data.locked`. A refusal with `data.pair`
//! is the engine's own reason as the error line, which names the pair's other
//! key and its value. Only a refusal with none of them hints the engine's own
//! reason: of `storage.default_dir`,
//! `tls.insecure_hosts`, `clipboard.extensions`, and `engine.idle_exit`.
//! A refused key the engine's settings lack is one its build does not have.

use std::time::Duration;

use bw_core::api::settings::{KindRefusal, SettingLayer, SettingLocked};
use bw_core::api::{ErrorData, ErrorKind, RefusedRule, RpcError};
use bw_core::folder_rule::FolderRule;
use bw_core::limit_rules::LimitRule;
use bw_core::retention::{RetentionRule, RetentionUnit};
use bw_core::setting_rules::AllowedValues;
use bw_core::units::{format_duration, format_size};
use bw_rpc_client::ClientError;

use super::view::{Settings, missing};
use crate::connect::Session;
use crate::exit;
use crate::failure::Failure;

/// The longest value quoted back; a longer one, such as a list of
/// categories, is left out.
const MAX_QUOTED: usize = 40;

/// A value that is not of its setting's kind or that the engine refuses.
pub fn invalid(key: &str, text: &str, reason: &str) -> Failure {
    let message = if text.len() <= MAX_QUOTED && !text.contains(['[', '{']) {
        format!("invalid value '{text}' for {key}")
    } else {
        format!("invalid value for {key}")
    };
    Failure::new(exit::USAGE, message).hint(reason)
}

/// What text of the wrong kind should be.
pub fn of_kind(refusal: KindRefusal) -> &'static str {
    match refusal {
        KindRefusal::NotAWholeNumber => "expected a whole number",
        KindRefusal::NotASwitch => "expected true or false",
        KindRefusal::NotJson => "expected JSON",
    }
}

pub async fn of_change(error: ClientError, (key, text): (&str, &str), client: &mut Session) -> Failure {
    let ClientError::Rpc(rpc) = &error else {
        return error.into();
    };
    let data = data_of(rpc);
    if let Some(locked) = data.as_ref().and_then(|data| data.locked.as_ref()) {
        return locked_failure(locked, client).await;
    }
    let Some(data) = data.filter(is_refused_value) else {
        return error.into();
    };
    if data.pair.is_some() {
        return error.into();
    }
    if let Some(lacking) = lacking(&[key], client).await {
        return lacking;
    }
    invalid(key, text, &reason(&data, &rpc.message))
}

pub async fn of_reset(error: ClientError, keys: &[String], client: &mut Session) -> Failure {
    let data = match &error {
        ClientError::Rpc(rpc) => data_of(rpc),
        _ => None,
    };
    if let Some(locked) = data.as_ref().and_then(|data| data.locked.as_ref()) {
        return locked_failure(locked, client).await;
    }
    if !data.as_ref().is_some_and(is_refused_value) {
        return error.into();
    }
    lacking(keys, client).await.unwrap_or_else(|| error.into())
}

/// The first of `keys`, refused, that the engine's settings do not hold:
/// its build lacks it, whatever words that build refused it with.
async fn lacking(keys: &[impl AsRef<str>], client: &mut Session) -> Option<Failure> {
    let view = match client.settings_get().await {
        Ok(view) => view,
        Err(error) => return Some(error.into()),
    };
    match Settings::new(view) {
        Ok(settings) => keys
            .iter()
            .map(AsRef::as_ref)
            .find(|key| !settings.has(key))
            .map(missing),
        Err(failure) => Some(failure),
    }
}

fn data_of(rpc: &RpcError) -> Option<ErrorData> {
    serde_json::from_value(rpc.data.clone()).ok()
}

fn is_refused_value(data: &ErrorData) -> bool {
    matches!(data.kind, ErrorKind::InvalidInput | ErrorKind::InvalidParams)
}

/// What a refused value should be, from the rule it broke, what its
/// setting allows, or where in the value it is; else the engine's reason.
/// Sizes and speeds are written in units, never in bytes.
fn reason(data: &ErrorData, message: &str) -> String {
    match data.rule {
        Some(RefusedRule::Limit(rule)) => return limit_reason(rule),
        Some(RefusedRule::Retention(rule)) => return retention_reason(rule),
        Some(RefusedRule::Folder(rule)) => return folder_reason(rule),
        Some(RefusedRule::Locator(_)) | None => {}
    }
    match (&data.allowed, &data.path) {
        (Some(allowed), _) => allowed_reason(allowed),
        (None, Some(path)) => format!("{path}: {message}"),
        (None, None) => message.to_owned(),
    }
}

/// What a refused folder should be, in the CLI's own hint for its rule
/// (P-162), one for each rule.
fn folder_reason(rule: FolderRule) -> String {
    match rule {
        FolderRule::NotAbsolute => "give the folder's full path.".to_owned(),
        FolderRule::NotFound => "create the folder first, or give one that exists.".to_owned(),
        FolderRule::NotADirectory => "that is a file; give a folder.".to_owned(),
        FolderRule::NotWritable => "give a folder bitwire can save to.".to_owned(),
    }
}

fn limit_reason(rule: LimitRule) -> String {
    match rule {
        LimitRule::OutOfRange { min, max } => {
            format!(
                "expected from {} to {} per second, such as 5MB",
                decimal(min),
                decimal(max)
            )
        }
        LimitRule::TooManyPresets { max } => format!("expected at most {max} speeds"),
        LimitRule::NotARate => "expected a size per second such as 5MB or 500KB, or unlimited".to_owned(),
    }
}

fn retention_reason(rule: RetentionRule) -> String {
    match rule {
        RetentionRule::NotARetention => {
            "expected forever, a number of days such as 30d, or a number of downloads such as 500 items"
                .to_owned()
        }
        RetentionRule::NotACount => {
            "expected a whole number of days or items, such as 30d or 500 items".to_owned()
        }
        RetentionRule::TooLarge { range } | RetentionRule::TooSmall { range } => {
            let unit = match range.unit {
                RetentionUnit::Days => "days",
                RetentionUnit::Items => "items",
            };
            format!("expected from {} to {} {unit}", range.min, range.max)
        }
    }
}

/// A speed bound in the largest decimal unit that holds it whole, as the
/// limits are set: `1KB`, `100GB`.
fn decimal(bytes: u64) -> String {
    let units = [("GB", 1_000_000_000), ("MB", 1_000_000), ("KB", 1_000)];
    let unit = units.iter().find(|(_, size)| bytes.is_multiple_of(*size));
    match unit {
        Some((name, size)) => format!("{}{name}", bytes / size),
        None => format!("{bytes}B"),
    }
}

fn allowed_reason(allowed: &AllowedValues) -> String {
    let millis = |count: u64| format_duration(Duration::from_millis(count));
    match allowed {
        AllowedValues::OneOf { values } => format!("expected one of {}", values.join(", ")),
        AllowedValues::WholeNumber { min, max } => format!("expected a whole number from {min} to {max}"),
        AllowedValues::Size { min, max } => {
            format!(
                "expected a size from {} to {}, such as 1MiB",
                format_size(*min),
                format_size(*max)
            )
        }
        AllowedValues::Duration { min, max } => {
            format!(
                "expected a duration from {} to {}, such as 30s",
                millis(*min),
                millis(*max)
            )
        }
    }
}

/// Who fixed the key, which the refusal names by layer; the origin comes
/// from the settings in effect.
async fn locked_failure(locked: &SettingLocked, client: &mut Session) -> Failure {
    let view = match client.settings_get().await {
        Ok(view) => view,
        Err(error) => return error.into(),
    };
    let origin = view["sources"][&locked.key]["origin"]
        .as_str()
        .map_or_else(|| locked.key.clone(), str::to_owned);
    let (who, fix) = match locked.layer {
        SettingLayer::Policy => (
            format!("the managed policy {origin}"),
            "ask your administrator to change the policy.",
        ),
        SettingLayer::Environment => (
            format!("the environment variable {origin}"),
            "start the engine without it to change this setting.",
        ),
        _ => (
            format!("the engine's {origin} flag"),
            "start the engine without it to change this setting.",
        ),
    };
    Failure::new(exit::FAILURE, format!("{} is fixed by {who}", locked.key)).hint(fix)
}
