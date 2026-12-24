//! What a package is read for: the engine that will run it and where it
//! comes from. A package this engine may not install or run is refused as
//! it is read, so no caller can skip the check (PLUGINS §3.1, §10).

use semver::Version;

use super::error::{PackageError, PackageErrorKind};
use crate::manifest::{Manifest, ManifestError, ManifestErrorKind};
use crate::wit::API_VERSION;

/// Where a package comes from, which decides the ids it may claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A local file or URL the person chose (PLUGINS §9.2).
    Sideloaded,
    /// Shipped with the engine (PLUGINS §13); only these may use `bitwire.*`.
    FirstParty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// This engine's version, which `min-engine` must not exceed.
    pub engine: Version,
    pub origin: Origin,
}

/// A pre-release part is ignored, so a `-dev` or `-rc` build of a release
/// takes the plugins that release takes (PLUGINS §3.1).
fn numbers(version: &Version) -> (u64, u64, u64) {
    (version.major, version.minor, version.patch)
}

impl Target {
    /// Refuses a manifest built for another `bitwire:plugin` version, one
    /// needing a newer engine, or a reserved id from outside the engine.
    pub(crate) fn check(&self, manifest: &Manifest) -> Result<(), PackageError> {
        let info = &manifest.plugin;
        if info.id.is_reserved() && self.origin != Origin::FirstParty {
            let reason = "the bitwire.* namespace is reserved for first-party plugins";
            return Err(ManifestError::new(ManifestErrorKind::ReservedId, "plugin.id", reason).into());
        }
        if info.api.to_string() != API_VERSION {
            let reason = format!(
                "it targets bitwire:plugin@{}; this engine runs {API_VERSION}",
                info.api
            );
            return Err(PackageError::new(PackageErrorKind::ApiMismatch, reason));
        }
        if numbers(&info.min_engine) > numbers(&self.engine) {
            let reason = format!(
                "it needs engine {} or newer; this is {}",
                info.min_engine, self.engine
            );
            return Err(PackageError::new(PackageErrorKind::EngineTooOld, reason));
        }
        Ok(())
    }
}
