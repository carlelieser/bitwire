//! Connection caps shared by every job: so many per host, so many overall
//! (FEATURES F-2.1, ARCHITECTURE §12.4). A connection opens only once it
//! holds a permit of both, and frees them as it ends. A changed limit
//! applies to connections that open afterwards; open ones keep running.
//! A host's caps also carry its quiet period after a `Retry-After`.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use bw_core::ids::JobId;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::Settings;
use crate::quiet::{HostQuiet, QuietHosts};
use crate::settings::LiveSettings;

/// A semaphore whose size can change while permits are out.
struct Cap {
    permits: Arc<Semaphore>,
    sizing: Mutex<Sizing>,
}

struct Sizing {
    limit: usize,
    /// Permits to drop as they return, after a limit fell below what was out.
    owed: usize,
}

/// One place under a [`Cap`]; dropping it frees the place, or retires it
/// when the cap shrank meanwhile.
struct Place {
    cap: Arc<Cap>,
    permit: Option<OwnedSemaphorePermit>,
}

impl Cap {
    fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            permits: Arc::new(Semaphore::new(limit)),
            sizing: Mutex::new(Sizing { limit, owed: 0 }),
        })
    }

    fn resize(&self, limit: usize) {
        let mut sizing = self.sizing.lock().expect("cap sizing lock");
        if limit >= sizing.limit {
            let growth = limit - sizing.limit;
            let cancelled = growth.min(sizing.owed);
            sizing.owed -= cancelled;
            self.permits.add_permits(growth - cancelled);
        } else {
            let shrink = sizing.limit - limit;
            sizing.owed += shrink - self.permits.forget_permits(shrink);
        }
        sizing.limit = limit;
    }

    fn try_acquire(self: &Arc<Self>) -> Option<Place> {
        let permit = Arc::clone(&self.permits).try_acquire_owned().ok()?;
        Some(self.place(permit))
    }

    async fn acquire(self: Arc<Self>) -> Place {
        let permit = Arc::clone(&self.permits)
            .acquire_owned()
            .await
            .expect("a cap is never closed");
        self.place(permit)
    }

    fn place(self: &Arc<Self>, permit: OwnedSemaphorePermit) -> Place {
        Place {
            cap: Arc::clone(self),
            permit: Some(permit),
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut sizing = self.cap.sizing.lock().expect("cap sizing lock");
        let Some(permit) = self.permit.take() else {
            return;
        };
        if sizing.owed > 0 {
            sizing.owed -= 1;
            permit.forget();
        }
    }
}

pub(crate) struct ConnectionCaps {
    per_host: AtomicUsize,
    global: Arc<Cap>,
    /// A host's cap lives while a job of that host holds it.
    hosts: Mutex<HashMap<String, Weak<Cap>>>,
    quiet: Arc<QuietHosts>,
    /// One resize at a time, each from the settings then in effect.
    syncing: Mutex<()>,
}

/// One connection's place under both caps; dropping it frees both.
pub(crate) struct Permit {
    _host: Option<Place>,
    _global: Place,
}

/// A permit being waited for, in line behind earlier requests.
pub(crate) type Acquiring = Pin<Box<dyn Future<Output = Permit> + Send>>;

/// The caps one job's connections count against.
#[derive(Clone)]
pub(crate) struct HostCaps {
    host: Option<Arc<Cap>>,
    global: Arc<Cap>,
    quiet: Option<HostQuiet>,
    is_quiet_waived: bool,
}

impl ConnectionCaps {
    pub fn new(settings: &Settings) -> Self {
        Self {
            per_host: AtomicUsize::new(settings.connections_per_host.max(1)),
            global: Cap::new(settings.connections_global.max(1)),
            hosts: Mutex::default(),
            quiet: Arc::default(),
            syncing: Mutex::default(),
        }
    }

    /// Resizes the caps to the limits now in `settings`.
    pub fn sync(&self, settings: &LiveSettings) {
        let _syncing = self.syncing.lock().expect("caps sync lock");
        let limits = settings.get();
        let per_host = limits.connections_per_host.max(1);
        self.per_host.store(per_host, Ordering::SeqCst);
        self.global.resize(limits.connections_global.max(1));
        let hosts = self.hosts.lock().expect("host caps lock");
        for cap in hosts.values().filter_map(Weak::upgrade) {
            cap.resize(per_host);
        }
    }

    /// The caps for connections to `host`; without one only the global cap applies.
    pub fn for_host(&self, host: Option<&str>) -> HostCaps {
        HostCaps {
            host: host.map(|host| self.host_cap(host)),
            global: Arc::clone(&self.global),
            quiet: host.map(|host| self.quiet(host)),
            is_quiet_waived: false,
        }
    }

    /// Makes `job`'s next attempt ignore its host's quiet period.
    pub fn waive_quiet(&self, job: JobId) {
        self.quiet.waive(job);
    }

    /// Whether the attempt that starts now ignores the quiet period.
    pub fn take_quiet_waiver(&self, job: JobId) -> bool {
        self.quiet.take_waiver(job)
    }

    pub fn quiet(&self, host: &str) -> HostQuiet {
        HostQuiet::new(Arc::clone(&self.quiet), host)
    }

    fn host_cap(&self, host: &str) -> Arc<Cap> {
        let mut hosts = self.hosts.lock().expect("host caps lock");
        hosts.retain(|_, cap| cap.strong_count() > 0);
        if let Some(cap) = hosts.get(host).and_then(Weak::upgrade) {
            return cap;
        }
        let cap = Cap::new(self.per_host.load(Ordering::SeqCst));
        hosts.insert(host.to_owned(), Arc::downgrade(&cap));
        cap
    }
}

impl HostCaps {
    /// The host's quiet period; `None` without a host. A reply still
    /// quiets it for other jobs when the caps ignore it.
    pub fn quiet(&self) -> Option<&HostQuiet> {
        self.quiet.as_ref()
    }

    /// When the quiet period that holds back these connections ends.
    pub fn quiet_until(&self, now: Instant) -> Option<Instant> {
        let quiet = self.quiet.as_ref().filter(|_| !self.is_quiet_waived);
        quiet.and_then(|quiet| quiet.until(now))
    }

    /// The same caps, opening connections whatever the host's quiet period.
    pub fn ignoring_quiet(self) -> Self {
        Self {
            is_quiet_waived: true,
            ..self
        }
    }

    /// A permit, if both caps have one free that no earlier request waits for.
    pub fn try_acquire(&self) -> Option<Permit> {
        let host = match &self.host {
            Some(cap) => Some(cap.try_acquire()?),
            None => None,
        };
        let global = self.global.try_acquire()?;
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
                Some(cap) => Some(cap.acquire().await),
                None => None,
            };
            let global = caps.global.acquire().await;
            Permit {
                _host: host,
                _global: global,
            }
        })
    }
}
