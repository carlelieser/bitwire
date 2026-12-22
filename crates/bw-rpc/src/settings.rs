//! `settings.get`, `settings.patch`, `settings.reset`, and
//! `engine.setLimits`, which sets `limits.download`.

use bw_app::Engine;
use bw_core::api::engine::{EngineLimits, SetLimitsParams};
use bw_core::api::settings::{SettingsPatch, SettingsResetParams};
use serde_json::Value;

use crate::errors::app_error;
use crate::{Outcome, parse, reply};

pub fn get(engine: &Engine) -> Outcome {
    reply(&engine.settings())
}

pub async fn patch(engine: &Engine, params: Value) -> Outcome {
    let patch: SettingsPatch = parse(params)?;
    let view = engine.patch_settings(&patch).await.map_err(app_error)?;
    reply(&view)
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

pub async fn reset(engine: &Engine, params: Value) -> Outcome {
    let params: SettingsResetParams = parse(params)?;
    let view = engine.reset_settings(params.keys).await.map_err(app_error)?;
    reply(&view)
}
