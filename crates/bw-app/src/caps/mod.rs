//! While a job that wants a connection holds none under a cap, no other
//! job takes more there, so it gets the next place that comes free.

mod cap;
mod permit;
mod shares;
mod waiting;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use bw_core::api::ConnectionLimit;
use bw_core::ids::JobId;
use bw_core::ports::ClockPort;
use bw_core::request::SourceRef;

use self::cap::{Cap, Place};
use self::permit::Quieting;
pub(crate) use self::permit::{Acquiring, Permit};
pub(crate) use self::shares::{Claims, Pressure};
pub(crate) use self::waiting::Waiting;
use crate::quiet::{HostQuiet, QuietHosts};
use crate::retry::Backoff;
use crate::settings::LiveSettings;
use crate::{Settings, hosts};

pub(crate) struct ConnectionCaps {
    per_host: AtomicUsize,
    backoff: Mutex<Backoff>,
    clock: Arc<dyn ClockPort>,
    global: Arc<Cap>,
    /// A host's cap lives while a job of that host holds it.
    hosts: Mutex<BTreeMap<String, Weak<Cap>>>,
    quiet: Arc<QuietHosts>,
    /// One resize at a time, each from the settings then in effect.
    syncing: Mutex<()>,
}

#[derive(Clone)]
pub(crate) struct HostCaps {
    host: Option<Arc<Cap>>,
    global: Arc<Cap>,
    quiet: Option<HostQuiet>,
    is_quiet_waived: bool,
    source: Arc<SourceRef>,
    backoff: Backoff,
    clock: Arc<dyn ClockPort>,
    /// A job's places count in the caps' shares, others' do not.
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

    /// A link without a host counts against the global cap only.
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

    pub fn for_job(&self, source: &SourceRef, job: JobId) -> HostCaps {
        HostCaps {
            owner: Some(job),
            ..self.for_source(source)
        }
    }

    pub fn waive_quiet(&self, job: JobId) {
        self.quiet.waive(job);
    }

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
    /// A reply still quiets the host for other jobs when the caps ignore it.
    pub fn quiet(&self) -> Option<&HostQuiet> {
        self.quiet.as_ref()
    }

    pub fn quiet_until(&self, now: Instant) -> Option<Instant> {
        let quiet = self.quiet.as_ref().filter(|_| !self.is_quiet_waived);
        quiet.and_then(|quiet| quiet.until(now))
    }

    pub async fn quieted(&self) -> Instant {
        match self.quiet.as_ref().filter(|_| !self.is_quiet_waived) {
            Some(quiet) => quiet.quieted(&*self.clock).await,
            None => std::future::pending().await,
        }
    }

    pub fn ignoring_quiet(self) -> Self {
        Self {
            is_quiet_waived: true,
            ..self
        }
    }

    /// While the owner holds no place under a cap, no other job takes more
    /// there.
    pub fn claim(&self) -> Option<Claims> {
        let job = self.owner?;
        let claims = self.caps().map(|cap| cap.claim(job)).collect();
        Some(Claims { _claims: claims })
    }

    pub fn is_held_back(&self) -> bool {
        self.holds_back(0)
    }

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

    /// Every request takes the host's cap, then the global one, so none
    /// waits on a request that waits on it.
    pub fn acquire(&self) -> Acquiring {
        self.acquire_noting(Waiting::default())
    }

    pub fn acquire_noting(&self, waiting: Waiting) -> Acquiring {
        let caps = self.clone();
        let quieting = self.quieting();
        let claims = self.claim();
        Box::pin(async move {
            let (host, global) = caps.places(&waiting).await;
            let permit = caps.permit(host, global, quieting);
            drop(claims);
            permit
        })
    }

    /// A host's limit lowered while the request waited for the global place
    /// holds it back too, so it waits for both again.
    async fn places(&self, waiting: &Waiting) -> (Option<Place>, Place) {
        loop {
            waiting.wait_for(ConnectionLimit::Host);
            let host = match &self.host {
                Some(cap) => Some(Arc::clone(cap).acquire().await),
                None => None,
            };
            waiting.wait_for(ConnectionLimit::Global);
            let global = Arc::clone(&self.global).acquire().await;
            match host.map(Place::unless_owed) {
                Some(None) => drop(global),
                host => return (host.flatten(), global),
            }
        }
    }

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
