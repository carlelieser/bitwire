//! Connection caps shared by every job: so many per host, so many overall
//! (FEATURES F-2.1, ARCHITECTURE §12.4). A connection opens only once it
//! holds a permit of both, and frees them as it ends.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::Settings;

pub(crate) struct ConnectionCaps {
    per_host: usize,
    global: Arc<Semaphore>,
    /// A host's cap lives while a job of that host holds it.
    hosts: Mutex<HashMap<String, Weak<Semaphore>>>,
}

/// One connection's place under both caps; dropping it frees both.
pub(crate) struct Permit {
    _host: Option<OwnedSemaphorePermit>,
    _global: OwnedSemaphorePermit,
}

/// A permit being waited for, in line behind earlier requests.
pub(crate) type Acquiring = Pin<Box<dyn Future<Output = Permit> + Send>>;

/// The caps one job's connections count against.
#[derive(Clone)]
pub(crate) struct HostCaps {
    host: Option<Arc<Semaphore>>,
    global: Arc<Semaphore>,
}

impl ConnectionCaps {
    pub fn new(settings: &Settings) -> Self {
        Self {
            per_host: settings.connections_per_host.max(1),
            global: Arc::new(Semaphore::new(settings.connections_global.max(1))),
            hosts: Mutex::default(),
        }
    }

    /// The caps for connections to `host`; without one only the global cap applies.
    pub fn for_host(&self, host: Option<&str>) -> HostCaps {
        HostCaps {
            host: host.map(|host| self.host_cap(host)),
            global: Arc::clone(&self.global),
        }
    }

    fn host_cap(&self, host: &str) -> Arc<Semaphore> {
        let mut hosts = self.hosts.lock().expect("host caps lock");
        hosts.retain(|_, cap| cap.strong_count() > 0);
        if let Some(cap) = hosts.get(host).and_then(Weak::upgrade) {
            return cap;
        }
        let cap = Arc::new(Semaphore::new(self.per_host));
        hosts.insert(host.to_owned(), Arc::downgrade(&cap));
        cap
    }
}

impl HostCaps {
    /// A permit, if both caps have one free that no earlier request waits for.
    pub fn try_acquire(&self) -> Option<Permit> {
        let host = self.host.clone().map(Semaphore::try_acquire_owned);
        let host = host.transpose().ok()?;
        let global = Arc::clone(&self.global).try_acquire_owned().ok()?;
        Some(Permit {
            _host: host,
            _global: global,
        })
    }

    /// Waits first come, first served for the host's cap, then the global
    /// one. Every request takes them in that order, so none waits on a
    /// request that waits on it.
    pub fn acquire(&self) -> Acquiring {
        let caps = self.clone();
        Box::pin(async move {
            let host = match caps.host {
                Some(cap) => Some(cap.acquire_owned().await.expect("a host cap is never closed")),
                None => None,
            };
            let global = caps
                .global
                .acquire_owned()
                .await
                .expect("the global cap is never closed");
            Permit {
                _host: host,
                _global: global,
            }
        })
    }
}
