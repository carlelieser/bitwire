//! A keyring store for tests whose reads wait on a gate and are counted,
//! with the thread each ran on, as a Secret Service that hangs would hold
//! them.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use keyring_core::api::{CredentialApi, CredentialStoreApi};
use keyring_core::{Credential, CredentialStore, Entry, mock};
use tokio::sync::Notify;

#[derive(Default)]
pub struct Seen {
    pub reads: HashMap<String, usize>,
    pub most_at_once: usize,
    pub threads: HashSet<String>,
    at_once: usize,
    is_open: bool,
}

#[derive(Default)]
pub struct Gate {
    seen: Mutex<Seen>,
    opened: Condvar,
    /// Notified as each read starts.
    pub entered: Notify,
}

impl Gate {
    pub fn open(&self) {
        self.lock().is_open = true;
        self.opened.notify_all();
    }

    pub fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.lock()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen.lock().expect("gate lock")
    }

    fn pass(&self, name: &str) {
        let mut seen = self.lock();
        *seen.reads.entry(name.to_owned()).or_default() += 1;
        seen.at_once += 1;
        seen.most_at_once = seen.most_at_once.max(seen.at_once);
        let thread = std::thread::current().name().unwrap_or("unnamed").to_owned();
        seen.threads.insert(thread);
        self.entered.notify_one();
        let mut seen = self
            .opened
            .wait_while(seen, |seen| !seen.is_open)
            .expect("gate lock");
        seen.at_once -= 1;
    }
}

/// The one gate the store opens with.
pub fn gate() -> &'static Gate {
    static GATE: OnceLock<Gate> = OnceLock::new();
    GATE.get_or_init(Gate::default)
}

pub fn open() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(Arc::new(Store(mock::Store::new()?)))
}

#[derive(Debug)]
struct Store(Arc<CredentialStore>);

impl CredentialStoreApi for Store {
    fn vendor(&self) -> String {
        "gated".to_owned()
    }

    fn id(&self) -> String {
        "gated".to_owned()
    }

    fn build(
        &self,
        service: &str,
        user: &str,
        modifiers: Option<&HashMap<&str, &str>>,
    ) -> keyring_core::Result<Entry> {
        let inner = self.0.build(service, user, modifiers)?;
        let credential = GatedCredential {
            inner,
            name: user.to_owned(),
        };
        Ok(Entry::new_with_credential(Arc::new(credential)))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Debug)]
struct GatedCredential {
    inner: Entry,
    name: String,
}

impl CredentialApi for GatedCredential {
    fn set_secret(&self, secret: &[u8]) -> keyring_core::Result<()> {
        self.inner.set_secret(secret)
    }

    fn get_secret(&self) -> keyring_core::Result<Vec<u8>> {
        gate().pass(&self.name);
        self.inner.get_secret()
    }

    fn delete_credential(&self) -> keyring_core::Result<()> {
        self.inner.delete_credential()
    }

    fn get_credential(&self) -> keyring_core::Result<Option<Arc<Credential>>> {
        Ok(None)
    }

    fn get_specifiers(&self) -> Option<(String, String)> {
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
