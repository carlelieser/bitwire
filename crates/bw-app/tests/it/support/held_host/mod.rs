//! An in-memory server that holds every request it gets, probes and range
//! requests alike, until the test answers it, counts how many are open at
//! once on each host and in all, and notes each arrival past a limit or
//! during a quiet period it asked for. A request counts against the host
//! of the link it was sent for, whoever answers it.

mod ledger;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bytes::Bytes;
use tokio::sync::{oneshot, watch};
use tokio::time::Instant;
use url::Url;

use self::ledger::{Answer, Ledger, Open};
pub use self::ledger::{Held, host_of};
use super::body;

#[derive(Default)]
pub struct HeldHost {
    ledger: Arc<Mutex<Ledger>>,
}

impl HeldHost {
    /// Sees every arrival, answer, and close.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.ledger.lock().expect("lock").changes.subscribe()
    }

    /// The requests waiting for an answer, oldest first.
    pub fn held(&self) -> Vec<Held> {
        let ledger = self.ledger.lock().expect("lock");
        ledger.held.iter().map(|(held, _)| held.clone()).collect()
    }

    /// Every request so far, in the order it arrived.
    pub fn arrived(&self) -> Vec<Held> {
        self.ledger.lock().expect("lock").arrived.clone()
    }

    /// The most requests ever open at once on one host, and in all.
    pub fn peaks(&self) -> (usize, usize) {
        let ledger = self.ledger.lock().expect("lock");
        (ledger.peak_per_host, ledger.peak)
    }

    pub fn serve(&self, id: u64) {
        self.answer(id, Answer::Serve);
    }

    /// Serves the request as the other host's answer, as after a redirect.
    pub fn redirect(&self, id: u64) {
        self.answer(id, Answer::Redirect);
    }

    /// Fails the request with a transient network error.
    pub fn fail(&self, id: u64) {
        self.answer(id, Answer::Fail);
    }

    /// Answers `429` with `Retry-After: after`, and from now on counts
    /// any request to the host before that time as a breach.
    pub fn busy(&self, id: u64, after: Duration) {
        let mut ledger = self.ledger.lock().expect("lock");
        let held = ledger.held.iter().find(|(held, _)| held.id == id);
        let host = held.expect("the request is held").0.host().to_owned();
        let until = Instant::now() + after;
        let quiet = ledger.quiet.entry(host).or_insert(until);
        *quiet = (*quiet).max(until);
        drop(ledger);
        self.answer(id, Answer::Busy(after));
    }

    /// From now on an arrival on a host with `per_host` open, or with
    /// `global` open in all, is a breach.
    pub fn set_limits(&self, per_host: usize, global: usize) {
        self.ledger.lock().expect("lock").limits = Some((per_host, global));
    }

    /// Each arrival that broke a limit or a quiet period, as it came.
    pub fn breaches(&self) -> Vec<String> {
        self.ledger.lock().expect("lock").breaches.clone()
    }

    /// Whether the server asked `host` for quiet that has not ended yet.
    pub fn is_quiet(&self, host: &str) -> bool {
        let ledger = self.ledger.lock().expect("lock");
        ledger
            .quiet
            .get(host)
            .is_some_and(|until| Instant::now() < *until)
    }

    /// Forgets every quiet period the server asked for, as an engine that
    /// restarts does (FEATURES F-2.3).
    pub fn forget_quiet(&self) {
        self.ledger.lock().expect("lock").quiet.clear();
    }

    /// How many requests are open for each link now.
    pub fn open_by_url(&self) -> HashMap<String, usize> {
        self.ledger.lock().expect("lock").open_urls.clone()
    }

    /// How many requests are open on `host` now.
    pub fn open_on(&self, host: &str) -> usize {
        let ledger = self.ledger.lock().expect("lock");
        ledger.open.get(host).copied().unwrap_or_default()
    }

    fn answer(&self, id: u64, answer: Answer) {
        let mut ledger = self.ledger.lock().expect("lock");
        let index = ledger.held.iter().position(|(held, _)| held.id == id);
        let (_, sender) = ledger.held.remove(index.expect("the request is held"));
        // A request whose caller gave up has nobody to answer.
        let _ = sender.send(answer);
        ledger.changes.report();
    }

    /// Counts `url`'s request as open and waits for its answer: whether
    /// it was served, and from where.
    async fn arrive(&self, url: &Url, is_probe: bool) -> (Open, Result<Option<Url>, ProtocolError>) {
        let host = url.host_str().unwrap_or_default().to_owned();
        let (sender, answer) = oneshot::channel();
        {
            let mut ledger = self.ledger.lock().expect("lock");
            ledger.next_id += 1;
            let held = Held {
                id: ledger.next_id,
                url: url.to_string(),
                is_probe,
                at: Instant::now(),
            };
            ledger.arrive(&held);
            ledger.held.push((held, sender));
            ledger.changes.report();
        }
        let open = Open {
            ledger: Arc::clone(&self.ledger),
            host,
            url: url.to_string(),
        };
        let answered = match answer.await.expect("the server lives") {
            Answer::Serve => Ok(None),
            Answer::Redirect => Ok(Some(moved(url))),
            Answer::Fail => Err(failure()),
            Answer::Busy(after) => Err(busy(after)),
        };
        (open, answered)
    }
}

fn failure() -> ProtocolError {
    AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        "the server dropped the request",
    )
    .into()
}

fn busy(after: Duration) -> ProtocolError {
    AdapterFailure {
        status: Some(429),
        ..AdapterFailure::new(
            JobErrorKind::HttpStatus,
            Retry::TransientAfter(after),
            "the server is busy",
        )
    }
    .into()
}

/// `url` on the other of the two hosts the tests use.
fn moved(url: &Url) -> Url {
    let mut moved = url.clone();
    let other = if url.host_str() == Some("example.com") {
        "example.org"
    } else {
        "example.com"
    };
    moved.set_host(Some(other)).expect("a host");
    moved
}

fn url_of(locator: &Locator) -> &Url {
    match locator {
        Locator::Url(url) => url,
        _ => panic!("the server answers URLs only"),
    }
}

#[async_trait]
impl ProtocolPort for HeldHost {
    fn id(&self) -> AdapterId {
        AdapterId::new("held")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        match locator {
            Locator::Url(_) => Handles::Scheme,
            _ => Handles::No,
        }
    }

    async fn probe(
        &self,
        source: &SourceRef,
        _context: &RequestContext,
        _options: RequestOptions,
    ) -> Result<Probe, ProtocolError> {
        let (_open, answered) = self.arrive(url_of(&source.locator), true).await;
        let redirected_to = answered?.map(Locator::Url);
        Ok(Probe {
            redirected_to,
            size: Some(body().len() as u64),
            has_ranges: true,
            validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
            suggested_name: Some("file.bin".to_owned()),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let (open, answered) = self.arrive(url_of(&request.source.locator), false).await;
        let answered_by = answered?;
        let whole = body();
        let end = request.range.end.min(whole.len() as u64);
        let start = usize::try_from(request.range.start).expect("in memory");
        let end = usize::try_from(end).expect("in memory");
        Ok(Box::new(Served {
            rest: Some(whole.slice(start..end)),
            answered_by,
            _open: open,
        }))
    }
}

/// A served range, sent in one chunk; open until dropped.
struct Served {
    rest: Option<Bytes>,
    answered_by: Option<Url>,
    _open: Open,
}

#[async_trait]
impl ByteStream for Served {
    async fn next_chunk(&mut self) -> Result<Option<Bytes>, ProtocolError> {
        Ok(self.rest.take())
    }

    fn content_digests(&self) -> Option<&ContentDigests> {
        None
    }

    fn answered_by(&self) -> Option<&Url> {
        self.answered_by.as_ref()
    }
}
