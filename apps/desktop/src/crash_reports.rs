//! The shell's crash reports: its panic hook writes one while the engine's
//! `telemetry.crash_reports` is on, as the shell last heard it.

use std::sync::{Mutex, PoisonError};

use bw_core::api::Request;
use bw_core::api::settings::SettingsChangedEvent;
use bw_crash::{Process, Reports, Switch};
use tauri::{AppHandle, Manager, Runtime};

use crate::link;

#[derive(Default)]
pub struct Keeping {
    switch: Switch,
    changes: Mutex<u64>,
}

impl Keeping {
    pub fn new(switch: Switch) -> Self {
        Self {
            switch,
            changes: Mutex::default(),
        }
    }

    pub fn changed(&self, is_on: bool) {
        let mut changes = self.heard();
        *changes += 1;
        self.switch.set(is_on);
    }

    pub fn changes(&self) -> u64 {
        *self.heard()
    }

    /// Ignored when a change came after the `settings.get` was sent: it is stale.
    pub fn learned(&self, is_on: bool, asked_after: u64) {
        let changes = self.heard();
        if *changes == asked_after {
            self.switch.set(is_on);
        }
    }

    pub fn is_on(&self) -> bool {
        self.switch.is_on()
    }

    fn heard(&self) -> std::sync::MutexGuard<'_, u64> {
        self.changes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn reports() -> Option<Reports> {
    Some(Reports::in_data_dir(&link::data_dir()?))
}

/// Off until the engine's setting is heard.
pub fn install() -> Keeping {
    match reports() {
        Some(reports) => {
            let wall = std::sync::Arc::new(bw_crash::system_wall);
            Keeping::new(bw_crash::install(reports, Process::Desktop, wall))
        }
        None => Keeping::default(),
    }
}

/// Called once the engine is reached, which has made the data folder; the hook
/// writes only once the folder passes the shell's own check (#489).
pub fn hold() {
    if let Some(reports) = reports() {
        drop(reports.hold_run(bw_crash::system_wall()));
    }
}

pub fn on_engine_event<R: Runtime>(app: &AppHandle<R>, event: &Request) {
    if event.method != "settings.changed" {
        return;
    }
    if let Ok(changed) = serde_json::from_value::<SettingsChangedEvent>(event.params.clone()) {
        app.state::<Keeping>()
            .changed(changed.settings.telemetry.crash_reports);
    }
}
