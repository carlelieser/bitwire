//! A connection to an engine that said hello, whose calls each have a
//! deadline, so a wedged engine fails the command instead of hanging it.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_core::api::settings::{CONFIG_NOT_PRIVATE_HINT, SettingsResetParams, config_not_private_warning};
use bw_crash::Switch;
use bw_rpc_client::{Client, ClientError};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The `-v` lines of a run: each request and how long it took.
pub type Log = Arc<Mutex<Vec<String>>>;

pub struct Session {
    client: Client,
    within: Duration,
    log: Option<Log>,
    crash_reports: Option<Switch>,
    config_warning: Option<String>,
}

impl Session {
    pub(super) fn new(client: Client, within: Duration) -> Self {
        Self {
            client,
            within,
            log: None,
            crash_reports: None,
            config_warning: None,
        }
    }

    /// The same session, saying in `log` what each call asked and how
    /// long the engine took to answer.
    pub(super) fn logging(self, log: Option<Log>) -> Self {
        Self { log, ..self }
    }

    /// The same session, setting the panic hook's switch from each answer
    /// that carries the settings.
    pub(super) fn keeping(self, crash_reports: Option<Switch>) -> Self {
        Self {
            crash_reports,
            ..self
        }
    }

    /// The settings an answer carried: the panic hook follows them, and
    /// the settings file's warning is kept. An engine whose build has no
    /// such setting leaves the switch as it is.
    pub fn heard(&mut self, view: &Value) {
        let is_on = view.get("telemetry.crash_reports").and_then(Value::as_bool);
        if let (Some(switch), Some(is_on)) = (&self.crash_reports, is_on) {
            switch.set(is_on);
        }
        if let Some(warning) = config_not_private(view) {
            self.config_warning = Some(warning);
        }
    }

    /// The `warning:` and `hint:` lines for a settings file others may
    /// read, once a settings answer said so (P-139).
    pub fn config_warning(&self) -> Option<&str> {
        self.config_warning.as_deref()
    }

    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        let began = tokio::time::Instant::now();
        let called = match tokio::time::timeout(self.within, self.client.call(method, params)).await {
            Ok(called) => called,
            Err(_) => Err(timed_out(method, self.within)),
        };
        let outcome = if called.is_ok() { "answered" } else { "failed" };
        self.note(format!(
            "{method} {outcome} in {} ms",
            began.elapsed().as_millis()
        ));
        called
    }

    /// `call`, its result read as a `T`.
    pub async fn call_as<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<T, ClientError> {
        decoded(self.call(method, params).await?)
    }

    fn note(&self, line: String) {
        if let Some(log) = &self.log {
            log.lock().expect("the log").push(line);
        }
    }

    /// `settings.get`'s answer as the engine sent it: an engine of
    /// another build may hold other keys than this one's `SettingsView`.
    pub async fn settings_get(&mut self) -> Result<Value, ClientError> {
        let value = self.call("settings.get", Value::Null).await?;
        self.settings_in(value)
    }

    pub async fn settings_reset(&mut self, params: &SettingsResetParams) -> Result<Value, ClientError> {
        let params =
            serde_json::to_value(params).map_err(|error| ClientError::Protocol(error.to_string()))?;
        let value = self.call("settings.reset", params).await?;
        self.settings_in(value)
    }

    /// The settings in `value`, which the panic hook follows.
    fn settings_in(&mut self, value: Value) -> Result<Value, ClientError> {
        self.heard(&value);
        Ok(value)
    }
}

/// The lines for `config_not_private` among `view`'s start warnings.
fn config_not_private(view: &Value) -> Option<String> {
    let warnings = view.get("startWarnings")?.as_array()?;
    let warning = warnings
        .iter()
        .find(|warning| warning.get("kind").and_then(Value::as_str) == Some("config_not_private"))?;
    let path = warning.get("path")?.as_str()?;
    let reason = warning.get("reason").and_then(Value::as_str);
    Some(format!(
        "warning: {}\nhint: {CONFIG_NOT_PRIVATE_HINT}",
        config_not_private_warning(path, reason)
    ))
}

fn decoded<T: DeserializeOwned>(value: Value) -> Result<T, ClientError> {
    serde_json::from_value(value).map_err(|error| ClientError::Protocol(error.to_string()))
}

/// A call the engine did not answer within its deadline.
pub(super) fn timed_out(what: &str, within: Duration) -> ClientError {
    let message = format!("{what} got no answer within {} s", within.as_secs());
    ClientError::Io(io::Error::new(io::ErrorKind::TimedOut, message))
}
