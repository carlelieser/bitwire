//! The capability broker (PLUGINS §4): every host import asks it first.
//! A capability is usable only when the manifest requests it, the user
//! granted it, and this host provides it; anything else is denied.

use std::collections::BTreeSet;
use std::fmt;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broker {
    granted: BTreeSet<Capability>,
    provided: BTreeSet<Capability>,
    kv_quota: u64,
}

impl Broker {
    /// The broker for one plugin: `grants` the user gave, kept only where
    /// the manifest requests them.
    pub fn new(manifest: &Manifest, grants: &[Capability]) -> Self {
        let granted = grants
            .iter()
            .copied()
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
            granted,
            provided: PROVIDED.into_iter().collect(),
            kv_quota,
        }
    }

    /// Refuses `capability` unless it is granted and provided.
    pub fn check(&self, capability: Capability) -> Result<(), Denial> {
        if !self.granted.contains(&capability) {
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

    /// Passes when any of `capabilities` is granted, as `net` needs either
    /// `network` or `sockets`; refuses with the first otherwise.
    pub fn check_granted_any(&self, capabilities: &[Capability]) -> Result<(), Denial> {
        let is_granted = capabilities
            .iter()
            .any(|capability| self.granted.contains(capability));
        match (is_granted, capabilities.first()) {
            (true, _) => Ok(()),
            (false, Some(&capability)) => Err(Denial {
                kind: DenialKind::Denied,
                capability,
            }),
            (false, None) => Ok(()),
        }
    }

    /// The most bytes the plugin's kv store may hold.
    pub fn kv_quota(&self) -> u64 {
        self.kv_quota
    }
}
