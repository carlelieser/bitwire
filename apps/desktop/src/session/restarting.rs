//! A session ends only once its engine was seen to stop; a failed stop keeps
//! the session and its calls (ARCHITECTURE §10.1).

use tauri::{AppHandle, Manager, Runtime};

use super::change::{Change, SessionInfo, announce};
use super::slot::Held;
use super::stopping::stop_engine;
use super::under_way::Press;
use super::{Connection, Session, close, joined, numbered, open};
use crate::link::{Failure, Reason};
use crate::update::{Installation, Kept, KeptPackage, Taken};

/// A press during another restart only joins it (#652).
pub async fn restart<R: Runtime>(app: &AppHandle<R>) -> Result<SessionInfo, Failure> {
    let connection = app.state::<Connection>();
    let Press::Restart(turn) = connection.restarts.press(&connection.current) else {
        let session = connection.session.lock().await;
        return joined(&connection, &session);
    };
    let mut session = connection.session.lock().await;
    if turn.is_joined() {
        return joined(&connection, &session);
    }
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

/// Returns only when the install failed or there was nothing to install.
pub async fn update<R: Runtime>(app: &AppHandle<R>) -> Installation {
    update_from(app, &KeptPackage).await
}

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

pub async fn stop<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let connection = app.state::<Connection>();
    let mut session = connection.session.lock().await;
    stop_engine(app).await?;
    close(app, &mut session);
    Ok(())
}

/// Undoes the Restarting announcement for windows after a failed stop.
fn announce_kept<R: Runtime>(app: &AppHandle<R>, connection: &Connection, session: &Held<'_, Session>) {
    match joined(connection, session) {
        Ok(info) => announce(app, Change::Connected { info }),
        Err(_) => announce(app, Change::Stopped),
    }
}
