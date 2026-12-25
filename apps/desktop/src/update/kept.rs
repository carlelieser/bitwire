//! The update kept from an earlier check, as Restart to update takes it and
//! installs it: a seam, so that the steps around it are tested in their
//! order without a signed package (A-6).

use std::future::Future;
use std::path::Path;

use tauri::{AppHandle, Runtime};

use super::release::Package;

pub trait Kept<R: Runtime>: Sync {
    type Package: Send;

    /// Takes the kept update out of its folder; `None` when there is none
    /// to install. Nothing is stopped.
    fn take(&self, app: &AppHandle<R>, data_dir: &Path) -> Result<Option<Self::Package>, String>;

    /// Installs `package`, then starts the app again; returns only when it
    /// failed. The engine must have stopped first.
    fn install(
        &self,
        app: &AppHandle<R>,
        package: Self::Package,
    ) -> impl Future<Output = Result<(), String>> + Send;
}

/// The package an earlier check downloaded beside the engine's data.
pub struct KeptPackage;

impl<R: Runtime> Kept<R> for KeptPackage {
    type Package = Package;

    fn take(&self, app: &AppHandle<R>, data_dir: &Path) -> Result<Option<Package>, String> {
        super::take_kept(app, data_dir)
    }

    fn install(
        &self,
        app: &AppHandle<R>,
        package: Package,
    ) -> impl Future<Output = Result<(), String>> + Send {
        super::install_taken(app, package)
    }
}
