//! The capability broker (PLUGINS §4): every host import asks it first.
//! A capability is usable only when the manifest requests it, the user
//! granted it, and this host provides it; anything else is denied.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Arc, RwLock};

use bw_core::plugin::Capability;

use crate::manifest::{DEFAULT_KV_QUOTA, Manifest, Scope};

/// The capabilities this build of the host can provide. Calls to others
/// are refused as `unsupported` even when granted.
pub const PROVIDED: [Capability; 1] = [Capability::Storage];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DenialKind {
    /// Not requested by the manifest, or not granted by the user.
    Denied,
    /// Granted, but this host does not provide it.
    Unsupported,
}

/// Why an import was refused; `capability_denied` to the job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Denial {
    pub kind: DenialKind,
    pub capability: Capability,
}

impl fmt::Display for Denial {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self.capability.name();
        match self.kind {
            DenialKind::Denied => write!(formatter, "capability {name} is not granted"),
            DenialKind::Unsupported => write!(formatter, "capability {name} is not available on this host"),
        }
    }
}

impl std::error::Error for Denial {}

/// The capabilities the user granted one plugin, shared by its running
/// instances: a revoke is seen by the next import, even one made by a
/// call already in flight.
#[derive(Clone, Debug, Default)]
pub struct Grants(Arc<RwLock<BTreeSet<Capability>>>);

impl Grants {
    pub fn new(granted: &[Capability]) -> Self {
        Self(Arc::new(RwLock::new(granted.iter().copied().collect())))
    }

    pub fn revoke(&self, capability: Capability) {
        self.0.write().expect("grants lock").remove(&capability);
    }

    pub fn contains(&self, capability: Capability) -> bool {
        self.0.read().expect("grants lock").contains(&capability)
    }
}

#[derive(Clone, Debug)]
pub struct Broker {
    requested: BTreeSet<Capability>,
    grants: Grants,
    provided: BTreeSet<Capability>,
    kv_quota: u64,
}

impl Broker {
    /// The broker for one plugin: `grants` the user gave, which count only
    /// where the manifest requests them.
    pub fn new(manifest: &Manifest, grants: &Grants) -> Self {
        let requested = Capability::ALL
            .into_iter()
            .filter(|capability| manifest.request(*capability).is_some())
            .collect();
        let kv_quota = manifest
            .request(Capability::Storage)
            .and_then(|request| match request.scope {
                Scope::Storage { quota } => Some(quota),
                _ => None,
            })
            .unwrap_or(DEFAULT_KV_QUOTA);
        Self {
            requested,
            grants: grants.clone(),
            provided: PROVIDED.into_iter().collect(),
            kv_quota,
        }
    }

    /// Refuses `capability` unless it is granted and provided.
    pub fn check(&self, capability: Capability) -> Result<(), Denial> {
        if !self.is_granted(capability) {
            return Err(Denial {
                kind: DenialKind::Denied,
                capability,
            });
        }
        if !self.provided.contains(&capability) {
            return Err(Denial {
                kind: DenialKind::Unsupported,
                capability,
            });
        }
        Ok(())
    }

    /// Passes when any of `capabilities` is provided and granted, as `net`
    /// needs `network` or `sockets`. Refuses as unsupported when this host
    /// provides none of them, granted or not, and otherwise as denied with
    /// the first it provides.
    pub fn check_any(&self, capabilities: &[Capability]) -> Result<(), Denial> {
        let mut provided = capabilities
            .iter()
            .copied()
            .filter(|capability| self.provided.contains(capability));
        let Some(first) = provided.clone().next() else {
            return match capabilities.first() {
                Some(&capability) => Err(Denial {
                    kind: DenialKind::Unsupported,
                    capability,
                }),
                None => Ok(()),
            };
        };
        if provided.any(|capability| self.is_granted(capability)) {
            return Ok(());
        }
        Err(Denial {
            kind: DenialKind::Denied,
            capability: first,
        })
    }

    fn is_granted(&self, capability: Capability) -> bool {
        self.requested.contains(&capability) && self.grants.contains(capability)
    }

    /// The most bytes the plugin's kv store may hold.
    pub fn kv_quota(&self) -> u64 {
        self.kv_quota
    }
}
