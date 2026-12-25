//! The kept update, behind a seam so the steps around it can be tested
//! without a signed package.

use std::future::Future;
use std::path::Path;

use bw_private::CheckedFolder;
use tauri::{AppHandle, Runtime};

use super::release::{self, NotRestored, Package};
use super::{cannot_keep, failed, forget_ready};
use crate::link;

#[derive(Debug)]
pub enum Taken<P> {
    Nothing,
    /// Failed its check; it is gone.
    Damaged,
    /// No newer than this app; it is gone.
    NotNewer,
    Package(P),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Installation {
    Installed,
    NothingKept,
    Damaged,
    NotNewer,
    Failed(String),
}

pub trait Kept<R: Runtime>: Sync {
    type Package: Send;

    fn take(&self, app: &AppHandle<R>, data_dir: &Path) -> Result<Taken<Self::Package>, String>;

    /// Returns only when the install failed. The engine must have stopped first.
    fn install(
        &self,
        app: &AppHandle<R>,
        package: Self::Package,
    ) -> impl Future<Output = Result<(), String>> + Send;
}

pub struct KeptPackage;

impl<R: Runtime> Kept<R> for KeptPackage {
    type Package = Package;

    fn take(&self, app: &AppHandle<R>, data_dir: &Path) -> Result<Taken<Package>, String> {
        take_checked(app, data_dir)
    }

    fn install(
        &self,
        app: &AppHandle<R>,
        package: Package,
    ) -> impl Future<Output = Result<(), String>> + Send {
        install_taken(app, package)
    }
}

/// The engine must have no session with this app.
pub async fn install_kept<R: Runtime>(
    app: &AppHandle<R>,
    data_dir: &Path,
    kept: &impl Kept<R>,
) -> Result<(), String> {
    match kept.take(app, data_dir)? {
        Taken::Package(package) => {
            link::stop(data_dir).await.map_err(|cause| failed(app, cause))?;
            kept.install(app, package).await
        }
        Taken::NotNewer => {
            forget_ready(app);
            Ok(())
        }
        Taken::Nothing | Taken::Damaged => Ok(()),
    }
}

/// A data folder that is missing, fails the shell's check, or that the engine's
/// start would still repair is neither read nor changed (#553).
pub fn take_checked<R: Runtime>(app: &AppHandle<R>, data_dir: &Path) -> Result<Taken<Package>, String> {
    let Some(data) = CheckedFolder::open(data_dir)
        .ok()
        .filter(CheckedFolder::can_write)
    else {
        return Ok(Taken::Nothing);
    };
    let is_kept = release::is_kept(&data);
    let package = Package::restore(app, &data);
    // One try only: a package that fails must not do so on every start.
    release::discard(&data).map_err(|error| cannot_keep(&error))?;
    Ok(match package {
        Ok(package) => Taken::Package(package),
        Err(NotRestored::NotNewer) => Taken::NotNewer,
        Err(NotRestored::Unusable) if is_kept => Taken::Damaged,
        Err(NotRestored::Unusable) => Taken::Nothing,
    })
}

/// The engine must have stopped first, so its files can change and its jobs
/// resume from their checkpoints.
pub async fn install_taken<R: Runtime>(app: &AppHandle<R>, package: Package) -> Result<(), String> {
    // Blocking: it unpacks, and may wait for the user to allow it.
    let installed = tauri::async_runtime::spawn_blocking(move || package.install())
        .await
        .map_err(|error| format!("The update failed: {error}."))
        .and_then(|unpacked| unpacked);
    installed.map_err(|cause| failed(app, cause))?;
    app.restart()
}
