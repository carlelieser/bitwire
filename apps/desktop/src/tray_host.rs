//! Whether the desktop has a host to show the tray icon, as it changes
//! (ARCHITECTURE §10.1). On Linux that is a StatusNotifierItem host,
//! registered with the session bus's StatusNotifierWatcher (GNOME has none
//! without an extension); elsewhere the system tray or menu bar, always
//! there. What a signal means is decided here, on every system; the Linux
//! code in [`bus`] only asks and listens.

use async_trait::async_trait;
use tokio::sync::Mutex;
use tokio::sync::mpsc::{self, UnboundedReceiver};

#[cfg(target_os = "linux")]
mod bus;
#[cfg(target_os = "linux")]
pub(crate) use bus::is_present;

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
    /// Starts watching: on Linux the session bus, on the async runtime;
    /// elsewhere there is a host, always.
    pub fn watch() -> Self {
        let (tell, told) = mpsc::unbounded_channel();
        #[cfg(target_os = "linux")]
        bus::follow(tell);
        #[cfg(not(target_os = "linux"))]
        let _ = tell.send(true);
        Self {
            told: Mutex::new(told),
        }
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

/// The meaning of a signal named `member`; `new_owner` is the watcher's
/// new owner when it is `NameOwnerChanged`, empty once the watcher has
/// left. A host counts only once the watcher says one is registered, so
/// neither a watcher coming nor a host registering is taken for one.
pub fn heard(member: &str, new_owner: Option<&str>) -> Option<Heard> {
    match member {
        "NameOwnerChanged" if new_owner.unwrap_or_default().is_empty() => Some(Heard::Gone),
        "NameOwnerChanged" | "StatusNotifierHostRegistered" | "StatusNotifierHostUnregistered" => {
            Some(Heard::AskAgain)
        }
        _ => None,
    }
}
