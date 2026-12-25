//! Whether the desktop has a host to show the tray icon, as it changes
//! (ARCHITECTURE §10.1). On Linux that is a StatusNotifierItem host,
//! registered with the session bus's StatusNotifierWatcher (GNOME has none
//! without an extension); elsewhere the system tray or menu bar, always
//! there. What a signal means, and that a watch which has ended counts as
//! no host, is decided here, on every system; the Linux code in [`bus`]
//! only asks and listens.

use std::future::Future;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::Mutex;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

#[cfg(target_os = "linux")]
mod bus;
#[cfg(target_os = "linux")]
pub(crate) use bus::is_present;

/// How long the watcher has to answer, on the watch's connection and on each
/// question the shell asks it; an answer that does not come in time counts
/// as no host.
pub const ANSWER_PATIENCE: Duration = Duration::from_secs(5);

/// The answer of `ask` when it comes within [`ANSWER_PATIENCE`], else `false`:
/// no host, the safe answer, as the window then stays shown. A late answer is
/// never heard, and `ask` is dropped at the deadline, so whatever it holds (a
/// bus connection, a thread) is released. Each question stands alone: none
/// waits for another, and none can act after its own deadline.
pub async fn answered_in_time(ask: impl Future<Output = bool>) -> bool {
    tokio::time::timeout(ANSWER_PATIENCE, ask).await.unwrap_or(false)
}

/// What shows tray icons on this desktop.
#[async_trait]
pub trait TrayHost: Send + Sync {
    /// Whether a host is there: first as asked now, then each time that may
    /// have changed. Never ends once nothing more can be told.
    async fn next(&self) -> bool;
}

/// The desktop's own, watched for as long as the app runs.
pub struct SystemTrayHost {
    told: Mutex<UnboundedReceiver<bool>>,
}

impl SystemTrayHost {
    /// Starts watching the session bus.
    #[cfg(target_os = "linux")]
    pub fn watch() -> Self {
        Self::following(bus::watch)
    }

    /// The system tray or menu bar is always there: this answers that a
    /// host is there once, and never anything else, so no window hidden
    /// there comes back.
    #[cfg(not(target_os = "linux"))]
    pub fn watch() -> Self {
        Self::told(true)
    }

    pub fn none() -> Self {
        Self::told(false)
    }

    fn told(is_present: bool) -> Self {
        let (tell, told) = mpsc::unbounded_channel();
        let _ = tell.send(is_present);
        Self {
            told: Mutex::new(told),
        }
    }

    /// Runs `watch` on the async runtime, telling what it tells, and then
    /// that no host is there once it has ended, however it ended: done,
    /// failed or panicked. A watch that can tell nothing more can no longer
    /// say that a host has gone, so its last answer is not kept.
    pub fn following<W, F>(watch: W) -> Self
    where
        W: FnOnce(UnboundedSender<bool>) -> F,
        F: Future<Output = ()> + Send + 'static,
    {
        let (tell, told) = mpsc::unbounded_channel();
        let ended = Ended(tell.clone());
        let watching = watch(tell);
        tauri::async_runtime::spawn(async move {
            let _ended = ended;
            watching.await;
        });
        Self {
            told: Mutex::new(told),
        }
    }
}

/// Tells that no host is there when dropped: as the watch ends, a panic
/// included.
struct Ended(UnboundedSender<bool>);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.send(false);
    }
}

#[async_trait]
impl TrayHost for SystemTrayHost {
    async fn next(&self) -> bool {
        let told = self.told.lock().await.recv().await;
        match told {
            Some(is_present) => is_present,
            None => std::future::pending().await,
        }
    }
}

/// What a session-bus signal the watch hears means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Whether a host is there may have changed: ask the watcher again.
    AskAgain,
    /// The watcher has gone, and with it every host.
    Gone,
}

/// The signals the watch listens for, and only those: the watcher's name
/// changing owner, a host registering or leaving, and the watcher's
/// properties changing.
pub const SIGNALS: [&str; 4] = [
    "NameOwnerChanged",
    "StatusNotifierHostRegistered",
    "StatusNotifierHostUnregistered",
    "PropertiesChanged",
];

/// The meaning of a signal named `member`; `new_owner` is the watcher's
/// new owner when it is `NameOwnerChanged`, empty once the watcher has
/// left. A host counts only once the watcher answers that one is
/// registered, so no signal is taken for one: neither a watcher coming, nor
/// a host registering, nor a property changing.
pub fn heard(member: &str, new_owner: Option<&str>) -> Option<Heard> {
    match member {
        "NameOwnerChanged" if new_owner.unwrap_or_default().is_empty() => Some(Heard::Gone),
        _ if SIGNALS.contains(&member) => Some(Heard::AskAgain),
        _ => None,
    }
}
