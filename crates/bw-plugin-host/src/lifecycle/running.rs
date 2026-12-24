//! Starting and stopping a stored plugin's instance.

use std::sync::Arc;

use bw_core::plugin::{PluginChange, PluginId};
use bw_core::ports::{DisabledReason, PluginRecord, PluginRefusal, PluginRefusalKind};
use tokio::sync::OwnedSemaphorePermit;

use super::{Lifecycle, read, store};
use crate::broker::Grants;
use crate::host::{Compiled, PluginSetup, ResolverInstance};
use crate::logs::{CallLog, Level};
use crate::package::Package;

/// A started plugin: its instance, and the grants its imports read at
/// each call, so a revoke reaches a call already in flight.
pub(super) struct Running {
    pub instance: ResolverInstance,
    pub grants: Grants,
}

/// A stored package as compiled, or why it did not compile, with the
/// digest it was read with.
pub(super) struct Loaded {
    digest: String,
    compiled: Result<Compiled, String>,
}

/// What `record`'s instance starts with: its id, grants and settings.
fn setup(record: &PluginRecord) -> PluginSetup {
    PluginSetup {
        id: record.id.clone(),
        grants: Grants::new(&record.grants),
        settings: record.settings.clone(),
    }
}

impl Lifecycle {
    /// Starts `record`'s plugin from its `loaded` package and stores it as
    /// on, or as off and failed when it does not start.
    pub(super) async fn start_loaded(
        &self,
        record: PluginRecord,
        loaded: Loaded,
    ) -> Result<PluginChange, PluginRefusal> {
        let started = match loaded.compiled {
            Ok(compiled) if loaded.digest == record.digest => self.instantiate(&record, &compiled).await,
            Ok(_) => Err("its package changed while it compiled".to_owned()),
            Err(message) => Err(message),
        };
        self.settle(record, started).await
    }

    /// Reads and compiles `record`'s stored package; call it without the
    /// change lock. It waits for its turn to compile before reading, so
    /// what it read is never left waiting behind another compile.
    pub(super) async fn load(&self, record: &PluginRecord) -> Result<Loaded, PluginRefusal> {
        let turn = Arc::clone(&self.compiling)
            .acquire_owned()
            .await
            .map_err(|error| {
                PluginRefusal::new(PluginRefusalKind::Store, error.to_string()).of(&record.id)
            })?;
        let compiled = self.compiled(record, turn).await?;
        Ok(Loaded {
            digest: record.digest.clone(),
            compiled,
        })
    }

    async fn compiled(
        &self,
        record: &PluginRecord,
        turn: OwnedSemaphorePermit,
    ) -> Result<Result<Compiled, String>, PluginRefusal> {
        let archive = self
            .state()
            .plugin_package(&record.id)
            .await
            .map_err(store)?
            .ok_or_else(|| {
                PluginRefusal::new(PluginRefusalKind::Store, "its package is missing").of(&record.id)
            })?;
        Ok(match read::package(&archive, &self.engine) {
            Ok(package) if package.digest.to_hex() != record.digest => {
                Err("its stored package is not the one it was installed with".to_owned())
            }
            Ok(package) => self.build(package, turn).await,
            Err(refusal) => Err(refusal.message),
        })
    }

    /// Compiles and links `package` once no other package compiles.
    pub(super) async fn compile(&self, package: Package) -> Result<Compiled, String> {
        let turn = Arc::clone(&self.compiling)
            .acquire_owned()
            .await
            .map_err(|error| error.to_string())?;
        self.build(package, turn).await
    }

    /// Compiles and links on a blocking thread, as compiling is slow. The
    /// compile holds `turn` until it ends, even if its caller is dropped.
    async fn build(&self, package: Package, turn: OwnedSemaphorePermit) -> Result<Compiled, String> {
        let host = Arc::clone(&self.host);
        tokio::task::spawn_blocking(move || {
            let compiled = host.compile(&package);
            drop(turn);
            compiled
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
    }

    /// Instantiates `compiled` once and drops it, so an export of the
    /// wrong type is refused (PLUGINS §8.1): nothing is granted, and
    /// nothing shared, the plugin's log and counters included, is written.
    pub(super) async fn check_instantiates(&self, id: &PluginId, compiled: &Compiled) -> Result<(), String> {
        ResolverInstance::check(&self.host, compiled, id)
            .await
            .map_err(|fault| fault.to_string())
    }

    pub(super) async fn instantiate(
        &self,
        record: &PluginRecord,
        compiled: &Compiled,
    ) -> Result<Running, String> {
        let setup = setup(record);
        let instance = ResolverInstance::start(&self.host, compiled, &setup)
            .await
            .map_err(|fault| fault.to_string())?;
        Ok(Running {
            instance,
            grants: setup.grants,
        })
    }

    /// Keeps a started instance, or logs why it did not start; stores the
    /// record either way.
    pub(super) async fn settle(
        &self,
        mut record: PluginRecord,
        started: Result<Running, String>,
    ) -> Result<PluginChange, PluginRefusal> {
        let change = match started {
            Ok(instance) => {
                self.running.lock().await.insert(record.id.clone(), instance);
                record.disabled = None;
                PluginChange::Enabled
            }
            Err(message) => {
                self.note(&record.id, &format!("it did not start: {message}"));
                record.disabled = Some(self.why_off(&record.id));
                PluginChange::Faulted
            }
        };
        record.updated_at = self.host.ports().clock.wall();
        self.state().put_plugin(record, None).await.map_err(store)?;
        Ok(change)
    }

    /// A plugin that did not start is off as failed, or for its faults once
    /// they reach the crash-loop limit (PLUGINS §5 "Faults").
    fn why_off(&self, id: &PluginId) -> DisabledReason {
        let ports = self.host.ports();
        if ports.activity.is_crash_looping(id, ports.clock.now()) {
            self.note(id, "turned off: it faulted too often in 10 minutes");
            DisabledReason::Faults
        } else {
            DisabledReason::Failed
        }
    }

    /// Calls `shutdown` on a running instance and drops it.
    pub(super) async fn stop(&self, id: &PluginId) {
        let running = self.running.lock().await.remove(id);
        if let Some(running) = running
            && let Err(fault) = running.instance.shutdown().await
        {
            self.note(id, &format!("shutdown failed: {fault}"));
        }
    }

    /// A line of the engine's own in the plugin's log.
    pub(super) fn note(&self, id: &PluginId, message: &str) {
        let ports = self.host.ports();
        let mut log = CallLog::new(Arc::clone(&ports.logs), id.clone(), "engine");
        log.write(ports.clock.wall(), Level::Error, message);
    }
}
