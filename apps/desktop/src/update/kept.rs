//! The update kept from an earlier check, as the start and Restart to
//! update take it and install it: a seam, so that the steps around it are
//! tested in their order without a signed package (A-6).

use std::future::Future;
use std::path::Path;

use bw_private::CheckedFolder;
use tauri::{AppHandle, Runtime};

use super::release::{self, NotRestored, Package};
use super::{cannot_keep, failed, forget_ready};
use crate::link;

/// What a take of the kept update found.
#[derive(Debug)]
pub enum Taken<P> {
    /// No update was kept.
    Nothing,
    /// One was kept and failed its check; it is gone.
    Damaged,
    /// One was kept that is no newer than this app; it is gone.
    NotNewer,
    Package(P),
}

/// How a press of **Restart to update** ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Installation {
    /// The install worked.
    Installed,
    /// No update was kept: nothing was stopped or changed.
    NothingKept,
    /// The kept update failed its check.
    Damaged,
    /// The kept update was no newer than this app: it is gone, and nothing
    /// was stopped.
    NotNewer,
    /// The install failed, for this reason.
    Failed(String),
}

pub trait Kept<R: Runtime>: Sync {
    type Package: Send;

    /// Takes the kept update out of its folder. Nothing is stopped.
    fn take(&self, app: &AppHandle<R>, data_dir: &Path) -> Result<Taken<Self::Package>, String>;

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

/// Installs the update `kept` keeps beside the engine's data in `data_dir`,
/// then starts the app again. Returns when there was none, or it was
/// damaged or no newer than this app, or it failed. The engine must have
/// no session with this app.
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

/// Takes the update kept from an earlier check beside the engine's data in
/// `data_dir` out of its folder, telling an update that was kept and failed
/// its check from none kept. Nothing is stopped. In a data folder that is
/// not there yet, or does not pass the shell's own check, or that the
/// engine's start would still repair, nothing is read or removed (A-160
/// S-1, #553).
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

/// Installs `package`, then starts the app again; returns only when it
/// failed. The engine must have stopped first, so its files can change and
/// its jobs resume from their checkpoints.
pub async fn install_taken<R: Runtime>(app: &AppHandle<R>, package: Package) -> Result<(), String> {
    // It unpacks, and may wait for the user to allow it.
    let installed = tauri::async_runtime::spawn_blocking(move || package.install())
        .await
        .map_err(|error| format!("The update failed: {error}."))
        .and_then(|unpacked| unpacked);
    installed.map_err(|cause| failed(app, cause))?;
    app.restart()
}
