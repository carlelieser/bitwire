//! Installing, removing, and regranting.

use bw_core::api::plugin::text;
use bw_core::plugin::{Capability, PluginChange, PluginId, Risk};
use bw_core::ports::{Grant, PluginInstall, PluginRecord, PluginRefusal, PluginRefusalKind};

use super::running::Loaded;
use super::{Lifecycle, read, store, stored_manifest, view};
use crate::broker::PROVIDED;
use crate::manifest::Manifest;
use crate::package::Package;

/// The longest compile or link error a refusal carries.
const MAX_REASON_CHARS: usize = 512;

impl Lifecycle {
    /// Reads, checks, compiles and instantiates the package once, calling
    /// nothing, before taking the change lock, so a slow file or
    /// compilation holds no other change up and an export of the wrong
    /// type is refused before anything is stored; the lock covers storing
    /// it and its `init`. An installed id is refused before compiling, and
    /// again under the lock.
    pub(super) async fn install_package(
        &self,
        install: PluginInstall,
    ) -> Result<(PluginId, PluginChange), PluginRefusal> {
        if !install.can_sideload {
            let reason = "plugins.allow_sideload is off, so packages cannot be installed from a file";
            return Err(PluginRefusal::new(PluginRefusalKind::SideloadingOff, reason));
        }
        let archive = read::archive(install.path).await?;
        let package = read::package(&archive, &self.engine)?;
        let record = self.reviewed(&package, &install.package_hash)?;
        let id = record.id.clone();
        let invalid = |message: String| {
            let reason = text::bounded(&message, MAX_REASON_CHARS);
            PluginRefusal::new(PluginRefusalKind::InvalidPackage, reason).of(&id)
        };
        self.refuse_installed(&id).await?;
        let compiled = self.compile(package).await.map_err(invalid)?;
        self.check_instantiates(&id, &compiled)
            .await
            .map_err(invalid)?;
        let _changing = self.changing.lock().await;
        self.refuse_installed(&id).await?;
        self.state()
            .put_plugin(record.clone(), Some(archive))
            .await
            .map_err(store)?;
        let started = self.instantiate(&record, &compiled).await;
        let change = match self.settle(record, started).await? {
            PluginChange::Enabled => PluginChange::Installed,
            other => other,
        };
        Ok((id, change))
    }

    /// The record to store for `package`, if it is the one reviewed: the
    /// `packageHash` the client sends is the digest of the package whose
    /// manifest the person approved, and it is the consent checked here.
    fn reviewed(&self, package: &Package, package_hash: &str) -> Result<PluginRecord, PluginRefusal> {
        let id = package.manifest.plugin.id.clone();
        let digest = package.digest.to_hex();
        if !digest.eq_ignore_ascii_case(package_hash) {
            let reason = "the package changed since it was inspected";
            return Err(PluginRefusal::new(PluginRefusalKind::DigestMismatch, reason).of(&id));
        }
        let now = self.host.ports().clock.wall();
        Ok(PluginRecord {
            id,
            version: package.manifest.plugin.version.to_string(),
            manifest: package.manifest_text.clone(),
            digest,
            is_verified: false,
            disabled: None,
            grants: granted_at_install(&package.manifest)?,
            settings: "{}".to_owned(),
            installed_at: now,
            updated_at: now,
        })
    }

    async fn refuse_installed(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        if self.state().plugin(id).await.map_err(store)?.is_some() {
            let reason = format!("{id} is already installed");
            return Err(PluginRefusal::new(PluginRefusalKind::AlreadyInstalled, reason).of(id));
        }
        Ok(())
    }

    /// Runs `on-uninstall` if it is running, then forgets it with its
    /// package, key-value store, log, and counters.
    pub(super) async fn remove(&self, id: &PluginId) -> Result<(), PluginRefusal> {
        self.record(id).await?;
        let running = self.running.lock().await.remove(id);
        if let Some(running) = running
            && let Err(fault) = running.instance.uninstall().await
        {
            self.note(id, &format!("on-uninstall failed: {fault}"));
        }
        self.state().delete_plugin(id).await.map_err(store)?;
        let ports = self.host.ports();
        ports.logs.clear(id);
        ports.activity.clear(id);
        Ok(())
    }

    /// Grants or revokes one requested capability; a running plugin is
    /// restarted so the change holds from its next call.
    pub(super) async fn regrant(
        &self,
        id: &PluginId,
        grant: Grant,
        loaded: Option<Loaded>,
    ) -> Result<PluginChange, PluginRefusal> {
        let mut record = self.record(id).await?;
        let capability = grant.capability;
        check_grantable(id, &record, grant)?;
        record.grants.retain(|granted| *granted != capability);
        if grant.is_granted {
            record.grants.push(capability);
        }
        record.updated_at = self.host.ports().clock.wall();
        let running = self
            .running
            .lock()
            .await
            .get(id)
            .map(|running| running.grants.clone());
        let (Some(grants), Some(loaded)) = (running, loaded) else {
            self.state().put_plugin(record, None).await.map_err(store)?;
            return Ok(PluginChange::Updated);
        };
        if !grant.is_granted {
            grants.revoke(capability);
        }
        self.stop(id).await;
        Ok(match self.start_loaded(record, loaded).await? {
            PluginChange::Enabled => PluginChange::Updated,
            other => other,
        })
    }
}

/// Refuses a grant change the manifest does not ask for, and a grant of
/// a capability this engine does not provide.
pub(super) fn check_grantable(id: &PluginId, record: &PluginRecord, grant: Grant) -> Result<(), PluginRefusal> {
    let capability = grant.capability;
    if stored_manifest(record)?.request(capability).is_none() {
        let reason = format!("{id} does not ask for {capability}");
        return Err(PluginRefusal::new(PluginRefusalKind::NotRequested, reason)
            .of(id)
            .about(capability));
    }
    if grant.is_granted && !PROVIDED.contains(&capability) {
        let reason = format!("it needs a newer version of Bitwire to {}", capability.action());
        return Err(
            PluginRefusal::new(PluginRefusalKind::UnsupportedCapability, reason)
                .of(id)
                .about(capability),
        );
    }
    Ok(())
}

/// What installing grants (PLUGINS §4, §8): each required capability
/// that is not high risk. A required capability this engine does not
/// provide refuses the install, and a high-risk one waits for
/// `plugin.grant`, so nothing becomes live without an approval.
fn granted_at_install(manifest: &Manifest) -> Result<Vec<Capability>, PluginRefusal> {
    let required = manifest
        .capabilities
        .iter()
        .filter(|request| !request.is_optional);
    let mut granted = Vec::new();
    for request in required {
        let capability = request.capability;
        if !PROVIDED.contains(&capability) {
            let reason = format!("it needs a newer version of Bitwire to {}", capability.action());
            return Err(
                PluginRefusal::new(PluginRefusalKind::UnsupportedCapability, reason)
                    .of(&manifest.plugin.id)
                    .about(capability),
            );
        }
        if view::risk(request) != Risk::High {
            granted.push(capability);
        }
    }
    Ok(granted)
}
