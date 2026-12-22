//! A connection to an engine that said hello, whose calls each have a
//! deadline, so a wedged engine fails the command instead of hanging it.

use std::io;
use std::time::Duration;

use bw_core::api::settings::{SettingsResetParams, SettingsView};
use bw_rpc_client::{Client, ClientError};
use serde_json::Value;

pub struct Session {
    client: Client,
    within: Duration,
}

impl Session {
    pub(super) fn new(client: Client, within: Duration) -> Self {
        Self { client, within }
    }

    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        match tokio::time::timeout(self.within, self.client.call(method, params)).await {
            Ok(called) => called,
            Err(_) => Err(timed_out(method, self.within)),
        }
    }

    pub async fn settings_get(&mut self) -> Result<SettingsView, ClientError> {
        let value = self.call("settings.get", Value::Null).await?;
        decoded(value)
    }

    pub async fn settings_reset(&mut self, params: &SettingsResetParams) -> Result<SettingsView, ClientError> {
        let params = serde_json::to_value(params).map_err(|error| ClientError::Protocol(error.to_string()))?;
        decoded(self.call("settings.reset", params).await?)
    }
}

fn decoded(value: Value) -> Result<SettingsView, ClientError> {
    serde_json::from_value(value).map_err(|error| ClientError::Protocol(error.to_string()))
}

/// A call the engine did not answer within its deadline.
pub(super) fn timed_out(what: &str, within: Duration) -> ClientError {
    let message = format!("{what} got no answer within {} s", within.as_secs());
    ClientError::Io(io::Error::new(io::ErrorKind::TimedOut, message))
}
