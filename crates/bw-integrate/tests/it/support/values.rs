use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::sync::{Arc, Mutex};

use bw_integrate::login_item::RunValues;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stored {
    Text(OsString),
    Bytes(Vec<u8>),
}

type Values = BTreeMap<(String, String), Stored>;

#[derive(Clone, Default)]
pub struct MemoryValues {
    values: Arc<Mutex<Values>>,
    dwords: Arc<Mutex<BTreeMap<(String, String), u32>>>,
    removals: Arc<Mutex<Vec<String>>>,
    failing_key: Option<&'static str>,
    refusing_key: Option<&'static str>,
    refusing_write_open_key: Option<&'static str>,
}

impl MemoryValues {
    pub fn failing_at(key: &'static str) -> Self {
        Self {
            failing_key: Some(key),
            ..Self::default()
        }
    }

    pub fn refusing_removal_at(key: &'static str) -> Self {
        Self {
            refusing_key: Some(key),
            ..Self::default()
        }
    }

    pub fn refusing_write_open_at(key: &'static str) -> Self {
        Self {
            refusing_write_open_key: Some(key),
            ..Self::default()
        }
    }

    pub fn put(&self, key: &str, name: &str, value: Stored) {
        self.values().insert((key.to_owned(), name.to_owned()), value);
    }

    pub fn get(&self, key: &str, name: &str) -> Option<Stored> {
        self.values().get(&(key.to_owned(), name.to_owned())).cloned()
    }

    pub fn put_dword(&self, key: &str, name: &str, value: u32) {
        self.dwords
            .lock()
            .expect("the dwords")
            .insert((key.to_owned(), name.to_owned()), value);
    }

    pub fn removals_at(&self, key: &str) -> usize {
        let removals = self.removals.lock().expect("the removals");
        removals.iter().filter(|removed| *removed == key).count()
    }

    pub fn is_empty(&self) -> bool {
        self.values().is_empty()
    }

    fn values(&self) -> std::sync::MutexGuard<'_, Values> {
        self.values.lock().expect("the values")
    }

    fn check(&self, key: &str) -> io::Result<()> {
        if self.failing_key == Some(key) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(())
    }
}

impl RunValues for MemoryValues {
    fn text(&self, key: &str, name: &str) -> io::Result<Option<OsString>> {
        self.check(key)?;
        match self.get(key, name) {
            Some(Stored::Text(text)) => Ok(Some(text)),
            Some(Stored::Bytes(_)) => Err(io::Error::other("not a string")),
            None => Ok(None),
        }
    }

    fn bytes(&self, key: &str, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.check(key)?;
        match self.get(key, name) {
            Some(Stored::Bytes(bytes)) => Ok(Some(bytes)),
            Some(Stored::Text(_)) => Err(io::Error::other("not binary")),
            None => Ok(None),
        }
    }

    fn set_text(&self, key: &str, name: &str, data: &OsStr) -> io::Result<()> {
        self.check(key)?;
        self.put(key, name, Stored::Text(data.to_owned()));
        Ok(())
    }

    fn remove(&self, key: &str, name: &str) -> io::Result<()> {
        self.check(key)?;
        self.removals.lock().expect("the removals").push(key.to_owned());
        if self.refusing_key == Some(key) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        self.values().remove(&(key.to_owned(), name.to_owned()));
        Ok(())
    }

    fn dword(&self, key: &str, name: &str) -> io::Result<Option<u32>> {
        self.check(key)?;
        Ok(self
            .dwords
            .lock()
            .expect("the dwords")
            .get(&(key.to_owned(), name.to_owned()))
            .copied())
    }

    fn open_for_write(&self, key: &str) -> io::Result<()> {
        self.check(key)?;
        if self.refusing_write_open_key == Some(key) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(())
    }
}
