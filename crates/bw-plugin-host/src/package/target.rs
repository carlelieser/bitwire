//! A package this engine may not install or run is refused as it is read,
//! so no caller can skip the check.

use semver::Version;

use super::error::{PackageError, PackageErrorKind};
use crate::manifest::{Manifest, ManifestError, ManifestErrorKind};
use crate::wit::API_VERSION;

/// Decides the ids a package may claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Sideloaded,
    /// Only these may use `bitwire.*`.
    FirstParty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub engine: Version,
    pub origin: Origin,
}

/// A pre-release part is ignored, so a `-dev` or `-rc` build of a release
/// takes the plugins that release takes.
fn numbers(version: &Version) -> (u64, u64, u64) {
    (version.major, version.minor, version.patch)
}

impl Target {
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
