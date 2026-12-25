//! The shell's crash reports (FEATURES F-7.3): its panic hook writes one
//! while the engine's `telemetry.crash_reports` is on, as the shell last
//! heard it, and the shell reads the saved reports of its data folder.

use std::sync::{Mutex, PoisonError};

use bw_core::api::Request;
use bw_core::api::settings::SettingsChangedEvent;
use bw_crash::{Process, Reports, Switch};
use tauri::{AppHandle, Manager, Runtime};

use crate::link;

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

/// The reports of the shell's data folder; none when it has no data
/// folder.
pub fn reports() -> Option<Reports> {
    Some(Reports::in_data_dir(&link::data_dir()?))
}

/// Installs the shell's panic hook, timed by the system clock as the
/// engine's is, and off until the engine's setting is heard.
pub fn install() -> Keeping {
    match reports() {
        Some(reports) => {
            let wall = std::sync::Arc::new(bw_crash::system_wall);
            Keeping::new(bw_crash::install(reports, Process::Desktop, wall))
        }
        None => Keeping::default(),
    }
}

/// Holds the shell's run in its data folder once the engine is reached,
/// which has made that folder by then: the hook writes there, and what it
/// kept before, only once the folder passes the shell's own check (#489).
/// Held already, it is held still.
pub fn hold() {
    if let Some(reports) = reports() {
        // A folder that does not pass gets no report.
        drop(reports.hold_run(bw_crash::system_wall()));
    }
}

/// Follows `telemetry.crash_reports` as it changes.
pub fn on_engine_event<R: Runtime>(app: &AppHandle<R>, event: &Request) {
    if event.method != "settings.changed" {
        return;
    }
    if let Ok(changed) = serde_json::from_value::<SettingsChangedEvent>(event.params.clone()) {
        app.state::<Keeping>()
            .changed(changed.settings.telemetry.crash_reports);
    }
}
