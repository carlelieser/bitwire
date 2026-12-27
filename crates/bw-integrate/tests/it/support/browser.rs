use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bw_integrate::browser::{HostRegistry, ManifestFiles};

#[derive(Clone, Default)]
pub struct MemoryManifestFiles {
    files: Arc<Mutex<BTreeMap<PathBuf, String>>>,
    writes: Arc<Mutex<usize>>,
    is_failing: bool,
}

impl MemoryManifestFiles {
    pub fn failing() -> Self {
        Self {
            is_failing: true,
            ..Self::default()
        }
    }

    pub fn put(&self, file: &Path, contents: &str) {
        self.files().insert(file.to_owned(), contents.to_owned());
    }

    pub fn get(&self, file: &Path) -> Option<String> {
        self.files().get(file).cloned()
    }

    pub fn writes(&self) -> usize {
        *self.writes.lock().expect("the writes")
    }

    fn files(&self) -> std::sync::MutexGuard<'_, BTreeMap<PathBuf, String>> {
        self.files.lock().expect("the files")
    }

    fn check(&self) -> io::Result<()> {
        if self.is_failing {
            return Err(io::Error::other("the disk is read-only"));
        }
        Ok(())
    }
}

impl ManifestFiles for MemoryManifestFiles {
    fn read(&self, file: &Path) -> io::Result<Option<String>> {
        self.check()?;
        Ok(self.get(file))
    }

    fn write(&self, file: &Path, contents: &str) -> io::Result<()> {
        self.check()?;
        *self.writes.lock().expect("the writes") += 1;
        self.put(file, contents);
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct MemoryHostRegistry {
    values: Arc<Mutex<BTreeMap<(String, String), OsString>>>,
}

impl MemoryHostRegistry {
    pub fn put(&self, key: &str, name: &str, value: impl Into<OsString>) {
        self.values()
            .insert((key.to_owned(), name.to_owned()), value.into());
    }

    pub fn get(&self, key: &str, name: &str) -> Option<OsString> {
        self.values().get(&(key.to_owned(), name.to_owned())).cloned()
    }

    fn values(&self) -> std::sync::MutexGuard<'_, BTreeMap<(String, String), OsString>> {
        self.values.lock().expect("the values")
    }
}

impl HostRegistry for MemoryHostRegistry {
    fn text(&self, key: &str, name: &str) -> io::Result<Option<OsString>> {
        Ok(self.get(key, name))
    }

    fn set_text(&self, key: &str, name: &str, data: &OsStr) -> io::Result<()> {
        self.put(key, name, data.to_os_string());
        Ok(())
    }
}
