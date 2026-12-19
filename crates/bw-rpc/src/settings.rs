//! `settings.get`, `settings.patch`, and `settings.reset`.

use bw_app::Engine;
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

pub async fn reset(engine: &Engine, params: Value) -> Outcome {
    let params: SettingsResetParams = parse(params)?;
    let view = engine.reset_settings(params.keys).await.map_err(app_error)?;
    reply(&view)
}
