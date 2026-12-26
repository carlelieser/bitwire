//! A connection to an engine that said hello, whose calls each have a
//! deadline, so a wedged engine fails the command instead of hanging it.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_core::api::events::SubscribeResult;
use bw_core::api::settings::{
    CONFIG_NOT_PRIVATE_HINT, SettingsResetParams, StartWarning, config_not_private_warning,
};
use bw_crash::Switch;
use bw_rpc_client::{Client, ClientError, Event};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub type Log = Arc<Mutex<Vec<String>>>;

pub type Warned = Arc<Mutex<Vec<StartWarning>>>;

pub struct Session {
    client: Client,
    within: Duration,
    log: Option<Log>,
    crash_reports: Option<Switch>,
    warned: Option<Warned>,
    config_warning: Option<String>,
}

impl Session {
    pub(super) fn new(client: Client, within: Duration) -> Self {
        Self {
            client,
            within,
            log: None,
            crash_reports: None,
            warned: None,
            config_warning: None,
        }
    }

    pub(super) fn warning_to(self, warned: Warned) -> Self {
        Self {
            warned: Some(warned),
            ..self
        }
    }

    pub(super) fn logging(self, log: Option<Log>) -> Self {
        Self { log, ..self }
    }

    pub(super) fn keeping(self, crash_reports: Option<Switch>) -> Self {
        Self {
            crash_reports,
            ..self
        }
    }

    /// An engine whose build has no such setting leaves the switch as it is.
    pub fn heard(&mut self, view: &Value) {
        let is_on = view.get("telemetry.crash_reports").and_then(Value::as_bool);
        if let (Some(switch), Some(is_on)) = (&self.crash_reports, is_on) {
            switch.set(is_on);
        }
        if let Some(warning) = config_not_private(view) {
            self.config_warning = Some(warning);
        }
    }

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
        if let Ok(answer) = &called {
            self.hear_warnings(answer);
        }
        called
    }

    /// A warning of a kind this build does not know is left out.
    fn hear_warnings(&self, answer: &Value) {
        let Some(warned) = &self.warned else {
            return;
        };
        if answer.get("sources").is_none() {
            return;
        }
        let listed = answer.get("startWarnings").and_then(Value::as_array);
        let heard = listed
            .into_iter()
            .flatten()
            .filter_map(|item| StartWarning::deserialize(item).ok());
        *warned.lock().expect("the warnings") = heard.collect();
    }

    pub async fn call_as<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<T, ClientError> {
        decoded(self.call(method, params).await?)
    }

    /// The kinds to receive; the engine always sends `events.resync`.
    pub async fn subscribe(&mut self, kinds: &[&str]) -> Result<SubscribeResult, ClientError> {
        let params = json!({ "kinds": kinds });
        decoded(self.call("events.subscribe", params).await?)
    }

    /// The next event the engine sent, with no deadline: an engine that is
    /// quiet says nothing until it has something to say.
    pub async fn next_event(&mut self) -> Result<Event, ClientError> {
        self.client.next_event().await
    }

    pub async fn unsubscribe(&mut self, subscription: u64) -> Result<(), ClientError> {
        let params = json!({ "subscription": subscription });
        self.call("events.unsubscribe", params).await?;
        Ok(())
    }

    fn note(&self, line: String) {
        if let Some(log) = &self.log {
            log.lock().expect("the log").push(line);
        }
    }

    /// An engine of another build may hold other keys than this one's `SettingsView`.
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

    fn settings_in(&mut self, value: Value) -> Result<Value, ClientError> {
        self.heard(&value);
        Ok(value)
    }
}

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

pub(super) fn timed_out(what: &str, within: Duration) -> ClientError {
    let message = format!("{what} got no answer within {} s", within.as_secs());
    ClientError::Io(io::Error::new(io::ErrorKind::TimedOut, message))
}
