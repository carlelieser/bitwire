//! What the held-host server knows: the requests it holds, how many are
//! open on each host, every arrival, and every arrival that broke a limit
//! or came while the server had asked its host for quiet.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bw_testkit::fakes::Changes;
use tokio::sync::oneshot;
use tokio::time::Instant;

/// One request the server holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub id: u64,
    pub url: String,
    pub is_probe: bool,
    /// When it arrived, on paused time.
    pub at: Instant,
}

impl Held {
    /// The host of the link it was sent for.
    pub fn host(&self) -> &str {
        host_of(&self.url)
    }
}

pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split('/').next().unwrap_or_default()
}

/// How the server answers a held request.
pub(super) enum Answer {
    Serve,
    /// Serves it as the other host's answer, after a redirect.
    Redirect,
    Fail,
    /// `429 Too Many Requests` with `Retry-After`.
    Busy(Duration),
}

#[derive(Default)]
pub(super) struct Ledger {
    pub next_id: u64,
    pub held: Vec<(Held, oneshot::Sender<Answer>)>,
    pub open: HashMap<String, usize>,
    /// Requests open for each link.
    pub open_urls: HashMap<String, usize>,
    pub peak_per_host: usize,
    pub peak: usize,
    /// Every request in the order it arrived.
    pub arrived: Vec<Held>,
    pub changes: Changes,
    /// The most requests that may be open on a host, and in all.
    pub limits: Option<(usize, usize)>,
    /// When each host the server asked for quiet may be sent to again.
    pub quiet: HashMap<String, Instant>,
    /// Each arrival that broke a limit or a quiet period.
    pub breaches: Vec<String>,
}

impl Ledger {
    pub fn open_now(&self) -> usize {
        self.open.values().sum()
    }

    /// Counts `held` as open, judging it against the limits and quiet
    /// periods in force before it came.
    pub fn arrive(&mut self, held: &Held) {
        let host = held.host().to_owned();
        let on_host = self.open.get(&host).copied().unwrap_or_default();
        if let Some((per_host, global)) = self.limits {
            if on_host >= per_host {
                self.breaches
                    .push(format!("{} with {on_host} open on its host", held.url));
            }
            if self.open_now() >= global {
                self.breaches
                    .push(format!("{} with {} open in all", held.url, self.open_now()));
            }
        }
        if self.quiet.get(&host).is_some_and(|until| held.at < *until) {
            self.breaches.push(format!("{} to a quiet host", held.url));
        }
        *self.open.entry(host).or_default() += 1;
        *self.open_urls.entry(held.url.clone()).or_default() += 1;
        self.peak_per_host = self.peak_per_host.max(on_host + 1);
        self.peak = self.peak.max(self.open_now());
        self.arrived.push(held.clone());
    }
}

/// Counts a request as open until it is dropped.
pub(super) struct Open {
    pub ledger: Arc<Mutex<Ledger>>,
    pub host: String,
    pub url: String,
}

impl Drop for Open {
    fn drop(&mut self) {
        let mut ledger = self.ledger.lock().expect("lock");
        let open = ledger.open.get_mut(&self.host).expect("counted on arrival");
        *open -= 1;
        let by_url = ledger.open_urls.get_mut(&self.url).expect("counted on arrival");
        *by_url -= 1;
        if *by_url == 0 {
            ledger.open_urls.remove(&self.url);
        }
        ledger.held.retain(|(_, answer)| !answer.is_closed());
        ledger.changes.report();
    }
}
