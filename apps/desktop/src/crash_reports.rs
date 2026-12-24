//! The shell's crash reports (FEATURES F-7.3): its panic hook writes one
//! while the engine's `telemetry.crash_reports` is on, as the shell last
//! heard it, and the shell reads the saved reports of its data folder.

use std::sync::{Mutex, PoisonError};

use bw_core::api::Request;
use bw_core::api::settings::SettingsChangedEvent;
use bw_core::ports::ClockPort;
use bw_crash::{Process, Reports, Switch};
use tauri::{AppHandle, Manager, Runtime};

use crate::link::{self, TokioClock};

/// `telemetry.crash_reports` as the shell last heard it, held in the
/// switch of its panic hook.
#[derive(Default)]
pub struct Keeping {
    switch: Switch,
    /// How many `settings.changed` came so far.
    changes: Mutex<u64>,
}

impl Keeping {
    pub fn new(switch: Switch) -> Self {
        Self {
            switch,
            changes: Mutex::default(),
        }
    }

    /// A `settings.changed`, which is always the latest.
    pub fn changed(&self, is_on: bool) {
        let mut changes = self.heard();
        *changes += 1;
        self.switch.set(is_on);
    }

    /// How many changes came so far; what [`Self::learned`] is told.
    pub fn changes(&self) -> u64 {
        *self.heard()
    }

    /// The answer to a `settings.get` sent after `asked_after` changes. It
    /// is older than any change that came since, and so left out then.
    pub fn learned(&self, is_on: bool, asked_after: u64) {
        let changes = self.heard();
        if *changes == asked_after {
            self.switch.set(is_on);
        }
    }

    pub fn is_on(&self) -> bool {
        self.switch.is_on()
    }

    /// The count, which nothing leaves half changed.
    fn heard(&self) -> std::sync::MutexGuard<'_, u64> {
        self.changes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The reports of the shell's data folder, timed by the shell's clock;
/// none when it has no data folder.
pub fn reports() -> Option<Reports> {
    let data_dir = link::data_dir()?;
    Some(Reports::in_data_dir(
        &data_dir,
        std::sync::Arc::new(|| TokioClock.wall()),
    ))
}

/// Installs the shell's panic hook, off until the engine's setting is heard.
pub fn install() -> Keeping {
    match reports() {
        Some(reports) => Keeping::new(bw_crash::install(reports, Process::Desktop)),
        None => Keeping::default(),
    }
}

/// Follows `telemetry.crash_reports` as it changes.
pub fn on_engine_event<R: Runtime>(app: &AppHandle<R>, event: &Request) {
    if event.method != "settings.changed" {
        return;
    }
    if let Ok(changed) = serde_json::from_value::<SettingsChangedEvent>(event.params.clone()) {
        app.state::<Keeping>().changed(changed.settings.crash_reports);
    }
}
