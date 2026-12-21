//! `settings.get`, `settings.patch`, `settings.reset`, and
//! `engine.setLimits`, which sets `limits.download`.

use bw_app::Engine;
use bw_core::api::engine::EngineLimits;
use bw_core::api::settings::{SettingsPatch, SettingsResetParams};
use serde_json::Value;

use crate::jobs::app_error;
use crate::{Outcome, parse, reply};

pub fn get(engine: &Engine) -> Outcome {
    reply(&engine.settings())
}

pub async fn patch(engine: &Engine, params: Value) -> Outcome {
    let patch: SettingsPatch = parse(params)?;
    let view = engine.patch_settings(&patch).await.map_err(app_error)?;
    reply(&view)
}

pub async fn set_limits(engine: &Engine, params: Value) -> Outcome {
    let limits: EngineLimits = parse(params)?;
    let download = engine
        .set_download_limit(limits.download)
        .await
        .map_err(app_error)?;
    reply(&EngineLimits { download })
}

pub async fn reset(engine: &Engine, params: Value) -> Outcome {
    let params: SettingsResetParams = parse(params)?;
    let view = engine.reset_settings(params.keys).await.map_err(app_error)?;
    reply(&view)
}
