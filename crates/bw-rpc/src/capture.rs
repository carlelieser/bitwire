//! The `capture.*` methods: the browser extension's connection (ARCHITECTURE
//! §9.2), over the capture token.

use bw_app::Engine;
use bw_core::api::capture::{
    BrowserConnectionView, CaptureSettings, ConnectParams, DEFAULT_RECENT, ListConnectedResult,
    ListRecentParams, ListRecentResult, MAX_RECENT, SetSiteRuleParams,
};
use bw_core::api::settings::SettingsView;
use bw_core::api::{ErrorKind, RpcError};
use serde_json::Value;

use crate::errors::{app_error, invalid_params};
use crate::{Outcome, parse, reply};

pub async fn call(engine: &Engine, method: &str, params: Value) -> Outcome {
    match method {
        "capture.connect" => connect(engine, params).await,
        "capture.listConnected" => list_connected(engine).await,
        "capture.listRecent" => list_recent(engine, params).await,
        "capture.getSettings" => settings(engine),
        "capture.setSiteRule" => set_site_rule(engine, params).await,
        _ => Err(RpcError::new(
            ErrorKind::Internal,
            format!("{method} has no handler"),
        )),
    }
}

async fn connect(engine: &Engine, params: Value) -> Outcome {
    let params: ConnectParams = parse(params)?;
    engine
        .note_browser_connected(&params.browser, &params.extension_id)
        .await
        .map_err(app_error)?;
    Ok(Value::Null)
}

async fn list_connected(engine: &Engine) -> Outcome {
    let connected = engine.connected_browsers().await.map_err(app_error)?;
    let views = connected
        .into_iter()
        .map(|(browser, connection)| BrowserConnectionView {
            browser,
            last_at: connection.last_at.0,
            extension_id: connection.extension_id,
        })
        .collect();
    reply(&ListConnectedResult { connected: views })
}

async fn list_recent(engine: &Engine, params: Value) -> Outcome {
    let params: ListRecentParams = parse(params)?;
    let limit = params.limit.unwrap_or(DEFAULT_RECENT);
    if limit > MAX_RECENT {
        return Err(invalid_params(format!(
            "capture.listRecent takes at most {MAX_RECENT} jobs"
        )));
    }
    let jobs = engine.recent_captured(limit).await.map_err(app_error)?;
    reply(&ListRecentResult { jobs })
}

fn settings(engine: &Engine) -> Outcome {
    let view = engine.settings();
    reply(&capture_settings(&view))
}

async fn set_site_rule(engine: &Engine, params: Value) -> Outcome {
    let params: SetSiteRuleParams = parse(params)?;
    engine
        .set_site_rule(&params.site, params.rule)
        .await
        .map_err(app_error)?;
    settings(engine)
}

fn capture_settings(view: &SettingsView) -> CaptureSettings {
    CaptureSettings {
        min_size: view.capture.min_size.clone(),
        site_rules: view.capture.site_rules.clone(),
        dialog: view.capture.dialog,
    }
}
