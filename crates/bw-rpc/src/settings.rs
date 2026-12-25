//! `settings.get`, `settings.patch`, `settings.reset`,
//! `engine.setLimits`, which sets `limits.download`,
//! `history.countExpired`, which counts what a `history.retention` would
//! remove, and `proxy.setPassword` and `proxy.clearPassword`.

use bw_app::{AppError, Engine};
use bw_core::api::engine::{EngineLimits, SetLimitsParams};
use bw_core::api::history::CountExpiredParams;
use bw_core::api::proxy::SetProxyPasswordParams;
use bw_core::api::settings::{READ_ONLY_KEYS, SettingsPatch, SettingsResetParams};
use bw_core::api::{ErrorData, ErrorKind, RefusalDetail, RpcError};
use bw_core::setting_rules::AllowedValues;
use serde_json::Value;

use crate::errors::app_error;
use crate::{Outcome, parse, reply};

/// Answers a `settings.*` method.
pub async fn call(engine: &Engine, method: &str, params: Value) -> Outcome {
    match method {
        "settings.get" => get(engine),
        "settings.patch" => patch(engine, params).await,
        "settings.reset" => reset(engine, params).await,
        _ => Err(RpcError::new(
            ErrorKind::Internal,
            format!("{method} has no handler"),
        )),
    }
}

fn get(engine: &Engine) -> Outcome {
    reply(&engine.settings())
}

/// A value of the right JSON type that the params' types still refuse, a
/// choice that is none or a number past the wire type, is refused as the
/// key's own rule words it, with its typed data; any other stays a refusal
/// of the params.
async fn patch(engine: &Engine, params: Value) -> Outcome {
    refuse_read_only(&params)?;
    let patch: SettingsPatch =
        parse(params.clone()).map_err(|error| refused_by_rule(&params).unwrap_or(error))?;
    let view = engine.patch_settings(&patch).await.map_err(app_error)?;
    reply(&view)
}

/// A key `settings.get` shows but no client sets, named as such.
fn refuse_read_only(params: &Value) -> Result<(), RpcError> {
    let named = READ_ONLY_KEYS.into_iter().find(|key| params.get(key).is_some());
    let Some(key) = named else {
        return Ok(());
    };
    let mut data = ErrorData::of(ErrorKind::InvalidInput);
    data.path = Some(key.to_owned());
    data.detail = Some(RefusalDetail::ReadOnly);
    Err(RpcError::with_data(data, format!("{key} is read only")))
}

fn refused_by_rule(params: &Value) -> Option<RpcError> {
    let entries = params.as_object()?;
    let refusal = entries.iter().find_map(|(key, value)| {
        bw_app::refusal_of(key, value).filter(|refusal| is_of_its_kind(refusal, value))
    })?;
    Some(app_error(refusal))
}

fn is_of_its_kind(refusal: &AppError, value: &Value) -> bool {
    let AppError::Setting(refusal) = refusal else {
        return false;
    };
    match refusal.allowed {
        AllowedValues::OneOf { .. } => value.is_string(),
        AllowedValues::WholeNumber { .. } => value.is_u64(),
        AllowedValues::Size { .. } | AllowedValues::Duration { .. } => false,
    }
}

/// Absent fields stay as they are; `null` lifts a limit.
pub async fn set_limits(engine: &Engine, params: Value) -> Outcome {
    let params: SetLimitsParams = parse(params)?;
    let download = match params.download {
        Some(limit) => engine.set_download_limit(limit).await.map_err(app_error)?,
        None => engine.download_limit(),
    };
    reply(&EngineLimits { download })
}

async fn reset(engine: &Engine, params: Value) -> Outcome {
    let params: SettingsResetParams = parse(params)?;
    let view = engine.reset_settings(params.keys).await.map_err(app_error)?;
    reply(&view)
}

pub async fn count_expired(engine: &Engine, params: Value) -> Outcome {
    let params: CountExpiredParams = parse(params)?;
    let counted = engine.count_expired(&params.retention).await.map_err(app_error)?;
    reply(&counted)
}

/// `proxy.setPassword` and `proxy.clearPassword`.
pub async fn proxy(engine: &Engine, method: &str, params: Value) -> Outcome {
    match method {
        "proxy.setPassword" => set_proxy_password(engine, params).await,
        "proxy.clearPassword" => clear_proxy_password(engine).await,
        _ => Err(RpcError::new(
            ErrorKind::Internal,
            format!("{method} has no handler"),
        )),
    }
}

async fn set_proxy_password(engine: &Engine, params: Value) -> Outcome {
    let params: SetProxyPasswordParams = parse(params)?;
    let view = engine
        .set_proxy_password(&params.password)
        .await
        .map_err(app_error)?;
    reply(&view)
}

async fn clear_proxy_password(engine: &Engine) -> Outcome {
    let view = engine.clear_proxy_password().await.map_err(app_error)?;
    reply(&view)
}
