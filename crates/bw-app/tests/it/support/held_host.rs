//! An in-memory server that holds every request it gets, probes and range
//! requests alike, until the test answers it, and counts how many are open
//! at once on each host and in all.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::job::JobErrorKind;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{AdapterFailure, ByteStream, ContentDigests, Probe, ProtocolError, ProtocolPort, Retry};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, SourceRef};
use bw_core::validator::Validator;
use bw_testkit::fakes::Changes;
use bytes::Bytes;
use tokio::sync::{oneshot, watch};
use url::Url;

use super::body;

/// One request the server holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub id: u64,
    pub url: String,
    pub is_probe: bool,
}

/// How the server answers a held request.
enum Answer {
    Serve,
    Fail,
}

#[derive(Default)]
struct Ledger {
    next_id: u64,
    held: Vec<(Held, oneshot::Sender<Answer>)>,
    open: HashMap<String, usize>,
    peak_per_host: usize,
    peak: usize,
    /// Every request in the order it arrived.
    arrived: Vec<Held>,
    changes: Changes,
}

impl Ledger {
    fn open_now(&self) -> usize {
        self.open.values().sum()
    }
}

#[derive(Default)]
pub struct HeldHost {
    ledger: Arc<Mutex<Ledger>>,
}

/// Counts a request as open until it is dropped.
struct Open {
    ledger: Arc<Mutex<Ledger>>,
    host: String,
}

impl Drop for Open {
    fn drop(&mut self) {
        let mut ledger = self.ledger.lock().expect("lock");
        let open = ledger.open.get_mut(&self.host).expect("counted on arrival");
        *open -= 1;
        ledger.held.retain(|(_, answer)| !answer.is_closed());
        ledger.changes.report();
    }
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

    /// Fails the request with a transient network error.
    pub fn fail(&self, id: u64) {
        self.answer(id, Answer::Fail);
    }

    fn answer(&self, id: u64, answer: Answer) {
        let mut ledger = self.ledger.lock().expect("lock");
        let index = ledger.held.iter().position(|(held, _)| held.id == id);
        let (_, sender) = ledger.held.remove(index.expect("the request is held"));
        // A request whose caller gave up has nobody to answer.
        let _ = sender.send(answer);
        ledger.changes.report();
    }

    /// Counts `url`'s request as open and waits for its answer.
    async fn arrive(&self, url: &Url, is_probe: bool) -> (Open, Result<(), ProtocolError>) {
        let host = url.host_str().unwrap_or_default().to_owned();
        let (sender, answer) = oneshot::channel();
        {
            let mut ledger = self.ledger.lock().expect("lock");
            ledger.next_id += 1;
            let held = Held {
                id: ledger.next_id,
                url: url.to_string(),
                is_probe,
            };
            let open = ledger.open.entry(host.clone()).or_default();
            *open += 1;
            let on_host = *open;
            ledger.peak_per_host = ledger.peak_per_host.max(on_host);
            ledger.peak = ledger.peak.max(ledger.open_now());
            ledger.arrived.push(held.clone());
            ledger.held.push((held, sender));
            ledger.changes.report();
        }
        let open = Open {
            ledger: Arc::clone(&self.ledger),
            host,
        };
        match answer.await.expect("the server lives") {
            Answer::Serve => (open, Ok(())),
            Answer::Fail => (open, Err(failure())),
        }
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
        answered?;
        Ok(Probe {
            size: Some(body().len() as u64),
            has_ranges: true,
            validator: Some(Validator::StrongEtag("\"v1\"".to_owned())),
            suggested_name: Some("file.bin".to_owned()),
            ..Probe::default()
        })
    }

    async fn open(&self, request: RangeRequest) -> Result<Box<dyn ByteStream>, ProtocolError> {
        let (open, answered) = self.arrive(url_of(&request.source.locator), false).await;
        answered?;
        let whole = body();
        let end = request.range.end.min(whole.len() as u64);
        let start = usize::try_from(request.range.start).expect("in memory");
        let end = usize::try_from(end).expect("in memory");
        Ok(Box::new(Served {
            rest: Some(whole.slice(start..end)),
            _open: open,
        }))
    }
}

/// A served range, sent in one chunk; open until dropped.
struct Served {
    rest: Option<Bytes>,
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
        None
    }
}
