use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::sync::{Arc, Mutex};

use bw_integrate::login_item::RunValues;

/// A stored registry value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stored {
    Text(OsString),
    Bytes(Vec<u8>),
}

type Values = BTreeMap<(String, String), Stored>;

/// The current user's values in memory; a clone shares them.
#[derive(Clone, Default)]
pub struct MemoryValues {
    values: Arc<Mutex<Values>>,
}

impl MemoryValues {
    pub fn put(&self, key: &str, name: &str, value: Stored) {
        self.values().insert((key.to_owned(), name.to_owned()), value);
    }

    pub fn get(&self, key: &str, name: &str) -> Option<Stored> {
        self.values().get(&(key.to_owned(), name.to_owned())).cloned()
    }

    pub fn is_empty(&self) -> bool {
        self.values().is_empty()
    }

    fn values(&self) -> std::sync::MutexGuard<'_, Values> {
        self.values.lock().expect("the values")
    }
}

impl RunValues for MemoryValues {
    fn text(&self, key: &str, name: &str) -> io::Result<Option<OsString>> {
        match self.get(key, name) {
            Some(Stored::Text(text)) => Ok(Some(text)),
            Some(Stored::Bytes(_)) => Err(io::Error::other("not a string")),
            None => Ok(None),
        }
    }

    fn bytes(&self, key: &str, name: &str) -> io::Result<Option<Vec<u8>>> {
        match self.get(key, name) {
            Some(Stored::Bytes(bytes)) => Ok(Some(bytes)),
            Some(Stored::Text(_)) => Err(io::Error::other("not binary")),
            None => Ok(None),
        }
    }

    fn set_text(&self, key: &str, name: &str, data: &OsStr) -> io::Result<()> {
        self.put(key, name, Stored::Text(data.to_owned()));
        Ok(())
    }

    fn remove(&self, key: &str, name: &str) -> io::Result<()> {
        self.values().remove(&(key.to_owned(), name.to_owned()));
        Ok(())
    }
}
