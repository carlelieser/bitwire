//! Ending a session to start its engine again, to install an update, or for
//! good. Each stops the engine first, so a session ends only once its
//! engine was seen to stop; a stop that fails keeps the session, its
//! generation, and the calls out on it (ARCHITECTURE §10.1).

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, Runtime};

use super::change::{Change, SessionInfo, announce};
use super::slot::Held;
use super::stopping::stop_engine;
use super::{Connection, Session, close, joined, numbered, open};
use crate::link::{Failure, Reason};
use crate::update::{Installation, Kept, KeptPackage, Taken};

/// Whether a restart is under way: one pressed meanwhile does nothing.
#[derive(Default)]
pub(super) struct Restarts(AtomicBool);

/// A restart under way, until it is dropped.
struct Turn<'a>(&'a AtomicBool);

impl Restarts {
    fn turn(&self) -> Option<Turn<'_>> {
        let was_under_way = self.0.swap(true, Ordering::SeqCst);
        (!was_under_way).then_some(Turn(&self.0))
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Stops the engine and starts it again. Every window is told it restarts
/// first. A stop that fails comes back as [`Reason::NotStopped`], the
/// session kept and told again with its generation (A-5). A restart pressed
/// while one is under way does nothing but hear the session that one leaves.
pub async fn restart<R: Runtime>(app: &AppHandle<R>) -> Result<SessionInfo, Failure> {
    let connection = app.state::<Connection>();
    let Some(_turn) = connection.restarts.turn() else {
        let session = connection.session.lock().await;
        return joined(&connection, &session);
    };
    let mut session = connection.session.lock().await;
    announce(app, Change::Restarting);
    if let Err(cause) = stop_engine(app).await {
        announce_kept(app, &connection, &session);
        return Err(Failure {
            cause,
            reason: Reason::NotStopped,
        });
    }
    drop(session.take());
    connection.current.start_again();
    let restarted = open(app, &mut session).await;
    if let Err(failure) = &restarted {
        announce(app, Change::Failed(numbered(&connection, failure.clone())));
    }
    restarted
}

/// Installs the update that is ready and starts the app again. Comes back
/// only when that failed, with the engine running again, or when there was
/// no update to install or it was damaged or no newer than this app. With
/// nothing to install the
/// session stays; a stop that fails keeps it as a restart's does.
pub async fn update<R: Runtime>(app: &AppHandle<R>) -> Installation {
    update_from(app, &KeptPackage).await
}

/// As [`update`], with the update `kept` keeps.
pub async fn update_from<R: Runtime>(app: &AppHandle<R>, kept: &impl Kept<R>) -> Installation {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    let package = match taken(app, &connection, kept) {
        Ok(package) => package,
        Err(ended) => return ended,
    };
    announce(app, Change::Restarting);
    if let Err(cause) = stop_engine(app).await {
        announce_kept(app, &connection, &session);
        return Installation::Failed(cause);
    }
    drop(session.take());
    let installed = kept.install(app, package).await;
    if let Err(failure) = open(app, &mut session).await {
        announce(app, Change::Failed(numbered(&connection, failure)));
    }
    installed.map_or_else(Installation::Failed, |()| Installation::Installed)
}

/// The kept update, or how the press ended without one.
fn taken<R: Runtime, K: Kept<R>>(
    app: &AppHandle<R>,
    connection: &Connection,
    kept: &K,
) -> Result<K::Package, Installation> {
    let folders = connection.folders().map_err(Installation::Failed)?;
    match kept.take(app, &folders.data).map_err(Installation::Failed)? {
        Taken::Package(package) => Ok(package),
        Taken::Nothing => Err(Installation::NothingKept),
        Taken::Damaged => Err(Installation::Damaged),
        Taken::NotNewer => Err(Installation::NotNewer),
    }
}

/// Stops the engine, which saves its work first, then ends its session; a
/// failed stop keeps the session.
pub async fn stop<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    stop_engine(app).await?;
    close(app, &mut session);
    Ok(())
}

/// Tells every window again of the session a failed stop kept, so each is
/// as it was before it was told of the restart; or that none is open.
fn announce_kept<R: Runtime>(app: &AppHandle<R>, connection: &Connection, session: &Held<'_, Session>) {
    match joined(connection, session) {
        Ok(info) => announce(app, Change::Connected { info }),
        Err(_) => announce(app, Change::Stopped),
    }
}
