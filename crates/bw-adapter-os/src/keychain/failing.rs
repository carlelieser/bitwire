//! A keyring store for tests whose every read fails with the error its
//! entry's name names.

use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;

use keyring_core::api::{CredentialApi, CredentialStoreApi};
use keyring_core::{Credential, CredentialStore, Entry, Error};

/// The entry names, each with whether unlocking the store would fix it.
pub const NAMES: [(&str, bool); 6] = [
    ("ambiguous", false),
    ("bad-encoding", false),
    ("bad-data", false),
    ("invalid", false),
    ("no-access", true),
    ("platform", true),
];

fn error(name: &str) -> Error {
    let platform = || Box::new(std::io::Error::other("refused")) as keyring_core::error::PlatformError;
    match name {
        "ambiguous" => Error::Ambiguous(Vec::new()),
        "bad-encoding" => Error::BadEncoding(vec![0xff]),
        "bad-data" => Error::BadDataFormat(vec![0xff], platform()),
        "invalid" => Error::Invalid("user".to_owned(), "empty".to_owned()),
        "no-access" => Error::NoStorageAccess(platform()),
        _ => Error::PlatformFailure(platform()),
    }
}

pub fn open() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(Arc::new(Store))
}

#[derive(Debug)]
struct Store;

impl CredentialStoreApi for Store {
    fn vendor(&self) -> String {
        "failing".to_owned()
    }

    fn id(&self) -> String {
        "failing".to_owned()
    }

    fn build(&self, _: &str, user: &str, _: Option<&HashMap<&str, &str>>) -> keyring_core::Result<Entry> {
        Ok(Entry::new_with_credential(Arc::new(Failing(user.to_owned()))))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Debug)]
struct Failing(String);

impl CredentialApi for Failing {
    fn set_secret(&self, _: &[u8]) -> keyring_core::Result<()> {
        Err(error(&self.0))
    }

    fn get_secret(&self) -> keyring_core::Result<Vec<u8>> {
        Err(error(&self.0))
    }

    fn delete_credential(&self) -> keyring_core::Result<()> {
        Err(error(&self.0))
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
