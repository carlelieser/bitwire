//! The plugins this engine runs (PLUGINS §8): sideloaded packages read,
//! installed, started with `lifecycle.init`, stopped, regranted, and
//! removed. Everything is stored through the [`PluginStatePort`]; running
//! instances live here.

mod change;
mod read;
mod running;
mod unavailable;
mod view;

pub use self::read::is_device_or_share;
pub use self::unavailable::Unavailable;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Poll;

use async_trait::async_trait;
use bw_core::api::plugin::{
    LogLevel, PluginInspectResult, PluginLogEntry, PluginLogsResult, PluginStatus, PluginView, Verification,
};
use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{
    DisabledReason, Grant, PluginInstall, PluginRecord, PluginRefusal, PluginRefusalKind, PluginStatePort,
    PluginsPort, StateError,
};
use semver::Version;
use tokio::sync::{Mutex, Semaphore};

use self::running::Running;
use crate::host::{PluginHost, SHUTDOWN_TIMEOUT};
use crate::logs::{Level, LogLine};
use crate::manifest::Manifest;

pub struct Lifecycle {
    host: Arc<PluginHost>,
    engine: Version,
    running: Mutex<BTreeMap<PluginId, Running>>,
    /// Held by every call that changes a plugin, so two never interleave;
    /// never held while a package compiles.
    changing: Mutex<()>,
    /// One package compiles at a time, whatever asked for it; the turn
    /// is held by the compile itself, so dropping its caller frees it
    /// only once the compile ends.
    compiling: Arc<Semaphore>,
}

impl Lifecycle {
    /// `engine` is this engine's version, which a package's `min-engine`
    /// is checked against.
    pub fn new(host: PluginHost, engine: Version) -> Self {
        Self {
            host: Arc::new(host),
            engine,
            running: Mutex::new(BTreeMap::new()),
            changing: Mutex::new(()),
            compiling: Arc::new(Semaphore::new(1)),
        }
    }

    /// Starts every stored plugin that is on, as the engine does once it
    /// serves. One that does not start (its package missing, its `init`
    /// failing or running past its timeout) stays off with the reason in
    /// its log and is listed as faulted; the rest still start. Only a
    /// store that cannot list plugins is refused.
    pub async fn resume(&self) -> Result<Vec<PluginId>, PluginRefusal> {
        let mut started = Vec::new();
        for record in self.state().plugins().await.map_err(store)? {
            if record.disabled.is_some() {
                continue;
            }
            let id = record.id.clone();
            match self.resume_one(record).await {
                Ok(PluginChange::Enabled) => started.push(id),
                Ok(_) => {}
                Err(refusal) => self.note(&id, &format!("it did not start: {}", refusal.message)),
            }
        }
        Ok(started)
    }

    /// Calls every running plugin's `shutdown` at once and drops them all,
    /// as the engine does when it exits: the calls together take at most
    /// [`SHUTDOWN_TIMEOUT`] on the engine's clock (PLUGINS §8.1).
    pub async fn shutdown(&self) {
        let running = std::mem::take(&mut *self.running.lock().await);
        let stops = running.into_iter().map(|(id, running)| async move {
            if let Err(fault) = running.instance.shutdown().await {
                self.note(&id, &format!("shutdown failed: {fault}"));
            }
        });
        tokio::select! {
            biased;
            () = all(stops.collect()) => {}
            () = self.host.ports().clock.sleep(SHUTDOWN_TIMEOUT) => {}
        }
    }

    /// Starts a stored plugin at resume, compiling it before the change
    /// lock is taken; one that something else changed meanwhile is left
    /// as it now is.
    async fn resume_one(&self, record: PluginRecord) -> Result<PluginChange, PluginRefusal> {
        let loaded = self.load(&record).await?;
        let _changing = self.changing.lock().await;
        let record = self.record(&record.id).await?;
        if record.disabled.is_some() || self.running.lock().await.contains_key(&record.id) {
            return Ok(PluginChange::Updated);
        }
        self.start_loaded(record, loaded).await
    }

    fn state(&self) -> &Arc<dyn PluginStatePort> {
        &self.host.ports().state
    }

    async fn record(&self, id: &PluginId) -> Result<PluginRecord, PluginRefusal> {
        self.state().plugin(id).await.map_err(store)?.ok_or_else(|| {
            PluginRefusal::new(
                PluginRefusalKind::UnknownPlugin,
                format!("no plugin {id} is installed"),
            )
            .of(id)
        })
    }

    async fn status(&self, record: &PluginRecord) -> PluginStatus {
        match record.disabled {
            Some(DisabledReason::User) => PluginStatus::Disabled,
            Some(DisabledReason::Faults | DisabledReason::Failed) => PluginStatus::Faulted,
            None if self.running.lock().await.contains_key(&record.id) => PluginStatus::Enabled,
            None => PluginStatus::Faulted,
        }
    }
}

#[async_trait]
impl PluginsPort for Lifecycle {
    async fn inspect(&self, path: PathBuf) -> Result<PluginInspectResult, PluginRefusal> {
        let archive = read::archive(path).await?;
        let package = read::package(&archive, &self.engine)?;
        Ok(PluginInspectResult {
            plugin: view::plugin(&package.manifest, &[], PluginStatus::Disabled),
            extensions: view::extensions(&package.manifest),
            verification: Verification::Unsigned,
            package_hash: package.digest.to_hex(),
        })
    }

    async fn install(&self, install: PluginInstall) -> Result<(PluginId, PluginChange), PluginRefusal> {
        self.install_package(install).await
    }

    async fn uninstall(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        let _changing = self.changing.lock().await;
        self.remove(id).await
    }

    async fn enable(&self, id: &PluginId) -> Result<PluginChange, PluginRefusal> {
        if self.running.lock().await.contains_key(id) {
            return Ok(PluginChange::Enabled);
        }
        let loaded = self.load(&self.record(id).await?).await?;
        let _changing = self.changing.lock().await;
        let mut record = self.record(id).await?;
        if self.running.lock().await.contains_key(id) {
            return Ok(PluginChange::Enabled);
        }
        if record.disabled == Some(DisabledReason::Faults) {
            // Turned on again after its faults turned it off: they are
            // forgiven, or its first call would be refused.
            self.host.ports().activity.forgive(id);
        }
        record.disabled = None;
        self.start_loaded(record, loaded).await
    }

    async fn disable(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        let _changing = self.changing.lock().await;
        let mut record = self.record(id).await?;
        // Saved before the plugin stops, so a crash between the two leaves
        // it off rather than started again at the next resume.
        record.disabled = Some(DisabledReason::User);
        record.updated_at = self.host.ports().clock.wall();
        self.state().put_plugin(record, None).await.map_err(store)?;
        self.stop(id).await;
        Ok(())
    }

    /// A running plugin restarts under its new grants: it is compiled
    /// first, outside the change lock, and compiled again should it have
    /// started meanwhile. A grant that will be refused is refused before
    /// anything compiles, and checked again under the lock.
    async fn set_grant(&self, id: &PluginId, grant: Grant) -> Result<PluginChange, PluginRefusal> {
        change::check_grantable(id, &self.record(id).await?, grant)?;
        loop {
            let is_running = self.running.lock().await.contains_key(id);
            let loaded = if is_running {
                Some(self.load(&self.record(id).await?).await?)
            } else {
                None
            };
            let _changing = self.changing.lock().await;
            if loaded.is_some() == self.running.lock().await.contains_key(id) {
                return self.regrant(id, grant, loaded).await;
            }
        }
    }

    async fn list(&self) -> Result<Vec<PluginView>, PluginRefusal> {
        let mut views = Vec::new();
        for record in self.state().plugins().await.map_err(store)? {
            views.push(match stored_manifest(&record) {
                Ok(manifest) => view::plugin(&manifest, &record.grants, self.status(&record).await),
                Err(refusal) => view::unreadable(&record, &refusal.message),
            });
        }
        Ok(views)
    }

    async fn logs(&self, id: &PluginId) -> Result<PluginLogsResult, PluginRefusal> {
        self.record(id).await?;
        let ports = self.host.ports();
        let summary = ports.activity.summary(id, ports.clock.now());
        Ok(PluginLogsResult {
            entries: ports.logs.lines(id).into_iter().map(entry).collect(),
            calls: summary.calls,
            faults: summary.faults,
            peak_memory_bytes: summary.peak_memory_bytes,
            dropped_events: 0,
            tasks: Vec::new(),
        })
    }
}

/// Runs `stops` together until every one is done.
async fn all<F: Future<Output = ()>>(stops: Vec<F>) {
    let mut stops: Vec<Pin<Box<F>>> = stops.into_iter().map(Box::pin).collect();
    std::future::poll_fn(|context| {
        stops.retain_mut(|stop| stop.as_mut().poll(context).is_pending());
        if stops.is_empty() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

fn store(error: StateError) -> PluginRefusal {
    PluginRefusal::new(PluginRefusalKind::Store, error.to_string())
}

/// The manifest stored at install, which was valid then.
fn stored_manifest(record: &PluginRecord) -> Result<Manifest, PluginRefusal> {
    Manifest::parse(&record.manifest).map_err(|error| {
        let reason = format!("the stored manifest no longer reads: {error}");
        PluginRefusal::new(PluginRefusalKind::InvalidPackage, reason).of(&record.id)
    })
}

fn entry(line: LogLine) -> PluginLogEntry {
    PluginLogEntry {
        at: line.at.0,
        level: match line.level {
            Level::Trace => LogLevel::Trace,
            Level::Debug => LogLevel::Debug,
            Level::Info => LogLevel::Info,
            Level::Warn => LogLevel::Warn,
            Level::Error => LogLevel::Error,
        },
        message: format!("{}: {}", line.source, line.message),
    }
}
