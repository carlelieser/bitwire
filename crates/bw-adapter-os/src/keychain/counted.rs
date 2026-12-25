//! A keyring store for tests that records, in order, the name of each
//! entry a read, write or delete reaches.

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use keyring_core::api::{CredentialApi, CredentialStoreApi};
use keyring_core::{Credential, CredentialStore, Entry, mock};

/// The names the store's calls reached, in order.
pub fn reached() -> Vec<String> {
    calls().lock().expect("counted lock").clone()
}

fn calls() -> &'static Mutex<Vec<String>> {
    static CALLS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    CALLS.get_or_init(Mutex::default)
}

fn reach(name: &str) {
    calls().lock().expect("counted lock").push(name.to_owned());
}

pub fn open() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(Arc::new(Store(mock::Store::new()?)))
}

#[derive(Debug)]
struct Store(Arc<CredentialStore>);

impl CredentialStoreApi for Store {
    fn vendor(&self) -> String {
        "counted".to_owned()
    }

    fn id(&self) -> String {
        "counted".to_owned()
    }

    fn build(
        &self,
        service: &str,
        user: &str,
        modifiers: Option<&HashMap<&str, &str>>,
    ) -> keyring_core::Result<Entry> {
        let inner = self.0.build(service, user, modifiers)?;
        let credential = Counted {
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
struct Counted {
    inner: Entry,
    name: String,
}

impl CredentialApi for Counted {
    fn set_secret(&self, secret: &[u8]) -> keyring_core::Result<()> {
        reach(&self.name);
        self.inner.set_secret(secret)
    }

    fn get_secret(&self) -> keyring_core::Result<Vec<u8>> {
        reach(&self.name);
        self.inner.get_secret()
    }

    fn delete_credential(&self) -> keyring_core::Result<()> {
        reach(&self.name);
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
