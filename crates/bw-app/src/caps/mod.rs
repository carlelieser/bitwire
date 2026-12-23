//! Connection caps shared by every job: so many per host, so many overall
//! (FEATURES F-2.1, ARCHITECTURE §12.4). A connection opens only once it
//! holds a permit of both, and frees them as it ends. A changed limit
//! applies to connections that open afterwards; open ones keep running.
//! A host's caps also carry its quiet period after a `Retry-After`. While
//! a job that wants a connection holds none under a cap, no other job takes
//! more there, so it gets the next place that comes free.

mod cap;
mod shares;

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use bw_core::ids::JobId;
use bw_core::ports::{ClockPort, ProtocolError};
use bw_core::request::SourceRef;

use self::cap::{Cap, Place};
pub(crate) use self::shares::{Claims, Pressure};
use crate::quiet::{HostQuiet, QuietHosts};
use crate::retry::Backoff;
use crate::settings::LiveSettings;
use crate::{Settings, hosts};

pub(crate) struct ConnectionCaps {
    per_host: AtomicUsize,
    /// How long a `Retry-After` quiets a host, as the settings say now.
    backoff: Mutex<Backoff>,
    clock: Arc<dyn ClockPort>,
    global: Arc<Cap>,
    /// A host's cap lives while a job of that host holds it.
    hosts: Mutex<HashMap<String, Weak<Cap>>>,
    quiet: Arc<QuietHosts>,
    /// One resize at a time, each from the settings then in effect.
    syncing: Mutex<()>,
}

/// One connection's place under both caps, granted for requests to one
/// source: a request takes its source from the permit, so it counts
/// against the host of the link it is sent for, whatever a redirect does.
/// Dropping it frees both places.
pub(crate) struct Permit {
    _host: Option<Place>,
    _global: Place,
    source: Arc<SourceRef>,
    quieting: Option<Quieting>,
}

/// What quiets a host after a `Retry-After`.
#[derive(Clone)]
struct Quieting {
    quiet: HostQuiet,
    backoff: Backoff,
    clock: Arc<dyn ClockPort>,
}

impl Permit {
    /// The source every request under this permit is sent for.
    pub fn source(&self) -> &SourceRef {
        &self.source
    }

    /// Quiets the permit's host for every request when `error` carries a
    /// `Retry-After`. The permit still holds its place, so no request
    /// waiting for it sends before the period is in force.
    pub fn hold_back(&self, error: &ProtocolError) {
        let (Some(quieting), ProtocolError::Failed(failure)) = (&self.quieting, error) else {
            return;
        };
        let now = quieting.clock.now();
        quieting.quiet.hold_back(failure, now, &quieting.backoff);
    }
}

/// A permit being waited for, in line behind earlier requests.
pub(crate) type Acquiring = Pin<Box<dyn Future<Output = Permit> + Send>>;

/// The caps the requests to one source count against.
#[derive(Clone)]
pub(crate) struct HostCaps {
    host: Option<Arc<Cap>>,
    global: Arc<Cap>,
    quiet: Option<HostQuiet>,
    is_quiet_waived: bool,
    source: Arc<SourceRef>,
    backoff: Backoff,
    clock: Arc<dyn ClockPort>,
    /// The job whose connections these are; a job's places count in the
    /// caps' shares, others' do not.
    owner: Option<JobId>,
}

impl ConnectionCaps {
    pub fn new(settings: &Settings, clock: Arc<dyn ClockPort>) -> Self {
        Self {
            per_host: AtomicUsize::new(settings.connections_per_host.max(1)),
            backoff: Mutex::new(Backoff::from(settings)),
            clock,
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
        *self.backoff.lock().expect("caps backoff lock") = Backoff::from(&*limits);
        self.global.resize(limits.connections_global.max(1));
        let hosts = self.hosts.lock().expect("host caps lock");
        for cap in hosts.values().filter_map(Weak::upgrade) {
            cap.resize(per_host);
        }
    }

    /// The caps for requests to `source`: its link's host's and the
    /// global one; a link without a host counts against the global cap only.
    pub fn for_source(&self, source: &SourceRef) -> HostCaps {
        let host = hosts::key(&source.locator);
        HostCaps {
            host: host.as_deref().map(|host| self.host_cap(host)),
            global: Arc::clone(&self.global),
            quiet: host.as_deref().map(|host| self.quiet(host)),
            is_quiet_waived: false,
            source: Arc::new(source.clone()),
            backoff: *self.backoff.lock().expect("caps backoff lock"),
            clock: Arc::clone(&self.clock),
            owner: None,
        }
    }

    /// The caps for `job`'s requests to `source`, its places counted in
    /// their shares.
    pub fn for_job(&self, source: &SourceRef, job: JobId) -> HostCaps {
        HostCaps {
            owner: Some(job),
            ..self.for_source(source)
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

    /// Claims a place for the owner under each cap until dropped: while it
    /// holds none there, no other job takes more. `None` for no job.
    pub fn claim(&self) -> Option<Claims> {
        let job = self.owner?;
        let claims = self.caps().map(|cap| cap.claim(job)).collect();
        Some(Claims { _claims: claims })
    }

    /// Whether the owner takes no more places: it holds one while a job
    /// that wants one holds none.
    pub fn is_held_back(&self) -> bool {
        self.holds_back(0)
    }

    /// Whether the owner lets go of the place it was just granted, as it
    /// holds another while a job that wants one holds none.
    pub fn gives_way(&self) -> bool {
        self.holds_back(1)
    }

    pub fn pressure(&self) -> Pressure {
        Pressure {
            host: self.host.as_ref().map(|cap| cap.changes()),
            global: self.global.changes(),
        }
    }

    fn holds_back(&self, keeping: usize) -> bool {
        let Some(job) = self.owner else {
            return false;
        };
        self.caps().any(|cap| cap.is_held_back(job, keeping))
    }

    fn caps(&self) -> impl Iterator<Item = &Arc<Cap>> {
        self.host.iter().chain(std::iter::once(&self.global))
    }

    fn quieting(&self) -> Option<Quieting> {
        let quiet = self.quiet.clone()?;
        Some(Quieting {
            quiet,
            backoff: self.backoff,
            clock: Arc::clone(&self.clock),
        })
    }

    /// A permit, if both caps have one free that no earlier request waits for.
    pub fn try_acquire(&self) -> Option<Permit> {
        let host = match &self.host {
            Some(cap) => Some(cap.try_acquire()?),
            None => None,
        };
        let global = self.global.try_acquire()?;
        Some(self.permit(host, global, self.quieting()))
    }

    /// Waits first come, first served for the host's cap, then the global
    /// one. Every request takes them in that order, so none waits on a
    /// request that waits on it. The owner wants a place from the call on.
    pub fn acquire(&self) -> Acquiring {
        let caps = self.clone();
        let quieting = self.quieting();
        let claims = self.claim();
        Box::pin(async move {
            let (host, global) = caps.places().await;
            let permit = caps.permit(host, global, quieting);
            drop(claims);
            permit
        })
    }

    /// A place under the host's cap, then one under the global cap. A
    /// host's limit lowered while the request waited for the global place
    /// holds it back too: its host place is retired, the global one goes
    /// to the next in line, and the request waits for both again.
    async fn places(&self) -> (Option<Place>, Place) {
        loop {
            let host = match &self.host {
                Some(cap) => Some(Arc::clone(cap).acquire().await),
                None => None,
            };
            let global = Arc::clone(&self.global).acquire().await;
            match host.map(Place::unless_owed) {
                Some(None) => drop(global),
                host => return (host.flatten(), global),
            }
        }
    }

    /// The permit of places taken under both caps, each the owner's from
    /// now on.
    fn permit(&self, mut host: Option<Place>, mut global: Place, quieting: Option<Quieting>) -> Permit {
        if let Some(job) = self.owner {
            host.iter_mut().for_each(|place| place.own(job));
            global.own(job);
        }
        Permit {
            _host: host,
            _global: global,
            source: Arc::clone(&self.source),
            quieting,
        }
    }
}
