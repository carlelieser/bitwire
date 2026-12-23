//! A clipboard and an app the tests set up, which keep what the monitor did.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use bitwire_desktop::clipboard::guard::{Copied, Skip};
use bitwire_desktop::clipboard::monitor::{Desk, Offer, Way};
use bitwire_desktop::clipboard::{Access, Board};

#[derive(Default)]
pub struct Clipboard {
    pub count: u64,
    pub content: Option<Result<Copied, String>>,
    pub count_fails: Option<String>,
    pub looks: usize,
    pub reads: usize,
    pub watched: Vec<bool>,
}

/// A clipboard the test copies to, counting how often the monitor looks and reads.
pub struct FakeBoard {
    pub access: Mutex<Result<Access, String>>,
    clipboard: Mutex<Clipboard>,
}

impl FakeBoard {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            access: Mutex::new(Ok(Access::Allowed)),
            clipboard: Mutex::default(),
        })
    }

    pub fn clipboard(&self) -> MutexGuard<'_, Clipboard> {
        self.clipboard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn put(&self, content: Result<Copied, String>) {
        let mut clipboard = self.clipboard();
        clipboard.count += 1;
        clipboard.content = Some(content);
    }

    pub fn copy(&self, text: &str) {
        self.put(Ok(Copied::Text(text.to_owned())));
    }
}

#[async_trait]
impl Board for FakeBoard {
    fn watch(&self, is_on: bool) {
        self.clipboard().watched.push(is_on);
    }

    async fn access(&self) -> Result<Access, String> {
        self.access.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    async fn change_count(&self) -> Result<u64, String> {
        let mut clipboard = self.clipboard();
        clipboard.looks += 1;
        clipboard.count_fails.clone().map_or(Ok(clipboard.count), Err)
    }

    async fn read(&self) -> Result<Copied, String> {
        let mut clipboard = self.clipboard();
        clipboard.reads += 1;
        clipboard
            .content
            .clone()
            .unwrap_or(Ok(Copied::Skipped(Skip::NoText)))
    }
}

/// The rest of the app as the test sets it, and what reached the person.
pub struct FakeDesk {
    pub is_on: bool,
    pub is_focused: bool,
    pub is_attended: bool,
    pub jobs: Vec<String>,
    pub offers: Mutex<Vec<Offer>>,
    pub failures: Mutex<Vec<String>>,
}

impl Default for FakeDesk {
    fn default() -> Self {
        Self {
            is_on: true,
            is_focused: true,
            is_attended: true,
            jobs: Vec::new(),
            offers: Mutex::default(),
            failures: Mutex::default(),
        }
    }
}

impl FakeDesk {
    pub fn offered(&self) -> Vec<(Vec<String>, Way)> {
        let offers = self.offers.lock().unwrap_or_else(PoisonError::into_inner);
        offers
            .iter()
            .map(|offer| {
                (
                    offer.links.iter().map(|link| link.url.clone()).collect(),
                    offer.way,
                )
            })
            .collect()
    }

    pub fn failures(&self) -> Vec<String> {
        self.failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Desk for FakeDesk {
    fn watching(&self) -> Option<Vec<String>> {
        self.is_on.then(|| vec!["iso".to_owned()])
    }

    fn is_focused(&self) -> bool {
        self.is_focused
    }

    fn is_attended(&self) -> bool {
        self.is_attended
    }

    fn is_job(&self, url: &str) -> bool {
        self.jobs.iter().any(|job| job == url)
    }

    fn offer(&self, offer: Offer) {
        self.offers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(offer);
    }

    fn failed(&self, cause: &str) {
        self.failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(cause.to_owned());
    }
}
