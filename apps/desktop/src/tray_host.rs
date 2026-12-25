//! Whether the desktop has a host to show the tray icon (ARCHITECTURE §10.1).
//! On Linux that is a StatusNotifierItem host, which GNOME lacks without an
//! extension; [`bus`] only asks and listens, and the decisions are made here.

use std::future::Future;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::Mutex;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

#[cfg(target_os = "linux")]
mod bus;
#[cfg(target_os = "linux")]
pub(crate) use bus::is_present;

pub const ANSWER_PATIENCE: Duration = Duration::from_secs(5);

/// A late answer counts as no host, the safe answer: the window then stays shown.
pub async fn answered_in_time(ask: impl Future<Output = bool>) -> bool {
    tokio::time::timeout(ANSWER_PATIENCE, ask).await.unwrap_or(false)
}

#[async_trait]
pub trait TrayHost: Send + Sync {
    /// Never ends once nothing more can be told.
    async fn next(&self) -> bool;
}

pub struct SystemTrayHost {
    told: Mutex<UnboundedReceiver<bool>>,
}

impl SystemTrayHost {
    #[cfg(target_os = "linux")]
    pub fn watch() -> Self {
        Self::following(bus::watch)
    }

    /// The system tray or menu bar is always there.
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

    /// Once `watch` ends, however it ended, no host is there: a watch that can
    /// tell nothing more can't say a host has gone, so its last answer is not kept.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    AskAgain,
    Gone,
}

pub const SIGNALS: [&str; 4] = [
    "NameOwnerChanged",
    "StatusNotifierHostRegistered",
    "StatusNotifierHostUnregistered",
    "PropertiesChanged",
];

/// A host counts only once the watcher answers that one is registered, so no
/// signal is taken for one.
pub fn heard(member: &str, new_owner: Option<&str>) -> Option<Heard> {
    match member {
        "NameOwnerChanged" if new_owner.unwrap_or_default().is_empty() => Some(Heard::Gone),
        _ if SIGNALS.contains(&member) => Some(Heard::AskAgain),
        _ => None,
    }
}
