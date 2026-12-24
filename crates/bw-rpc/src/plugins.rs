//! `plugin.*` (PLUGINS §8): sideloaded plugins, installed, turned on and
//! off, granted, and removed.

use std::path::PathBuf;

use bw_app::Engine;
use bw_core::api::plugin::{
    PluginCapabilityParams, PluginDone, PluginIdParams, PluginInspectParams, PluginInstallParams,
    PluginUninstallParams,
};
use bw_core::api::{ErrorKind, RpcError};
use bw_core::plugin::PluginId;
use bw_core::ports::Grant;
use serde_json::Value;

use crate::errors::{app_error, invalid_params};
use crate::{Outcome, parse, reply};

pub async fn call(engine: &Engine, method: &str, params: Value) -> Outcome {
    match method {
        "plugin.list" => reply(&engine.plugins().await.map_err(app_error)?),
        "plugin.inspect" => inspect(engine, params).await,
        "plugin.install" => install(engine, params).await,
        "plugin.uninstall" => uninstall(engine, params).await,
        "plugin.enable" => enable(engine, params).await,
        "plugin.disable" => disable(engine, params).await,
        "plugin.grant" => grant(engine, params, true).await,
        "plugin.revoke" => grant(engine, params, false).await,
        "plugin.logs" => logs(engine, params).await,
        _ => Err(RpcError::new(
            ErrorKind::Internal,
            format!("{method} has no handler"),
        )),
    }
}

fn plugin_id(id: &str) -> Result<PluginId, RpcError> {
    id.parse().map_err(|_| invalid_params("id is not a plugin id"))
}

async fn inspect(engine: &Engine, params: Value) -> Outcome {
    let params: PluginInspectParams = parse(params)?;
    let inspected = engine
        .inspect_plugin(PathBuf::from(params.path))
        .await
        .map_err(app_error)?;
    reply(&inspected)
}

async fn install(engine: &Engine, params: Value) -> Outcome {
    let params: PluginInstallParams = parse(params)?;
    engine
        .install_plugin(PathBuf::from(params.path), params.package_hash)
        .await
        .map_err(app_error)?;
    reply(&PluginDone {})
}

/// `keepCredentials` asks nothing yet: no plugin can save credentials
/// until the `credentials` import lands.
async fn uninstall(engine: &Engine, params: Value) -> Outcome {
    let params: PluginUninstallParams = parse(params)?;
    let id = plugin_id(&params.id)?;
    engine.uninstall_plugin(&id).await.map_err(app_error)?;
    reply(&PluginDone {})
}

async fn enable(engine: &Engine, params: Value) -> Outcome {
    let params: PluginIdParams = parse(params)?;
    engine
        .enable_plugin(&plugin_id(&params.id)?)
        .await
        .map_err(app_error)?;
    reply(&PluginDone {})
}

async fn disable(engine: &Engine, params: Value) -> Outcome {
    let params: PluginIdParams = parse(params)?;
    engine
        .disable_plugin(&plugin_id(&params.id)?)
        .await
        .map_err(app_error)?;
    reply(&PluginDone {})
}

async fn grant(engine: &Engine, params: Value, is_granted: bool) -> Outcome {
    let params: PluginCapabilityParams = parse(params)?;
    let grant = Grant {
        capability: params.capability.into(),
        is_granted,
    };
    engine
        .set_plugin_grant(&plugin_id(&params.id)?, grant)
        .await
        .map_err(app_error)?;
    reply(&PluginDone {})
}

async fn logs(engine: &Engine, params: Value) -> Outcome {
    let params: PluginIdParams = parse(params)?;
    let logs = engine
        .plugin_logs(&plugin_id(&params.id)?)
        .await
        .map_err(app_error)?;
    reply(&logs)
}
