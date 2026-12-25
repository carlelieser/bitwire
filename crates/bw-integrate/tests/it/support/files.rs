use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bw_integrate::login_item::AutostartFiles;

/// Files in memory; a clone shares them, so a test reads what the item wrote.
#[derive(Clone, Default)]
pub struct MemoryFiles {
    files: Arc<Mutex<BTreeMap<PathBuf, String>>>,
    is_failing: bool,
}

impl MemoryFiles {
    /// Every call fails, as a read-only or full disk does.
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

    pub fn is_empty(&self) -> bool {
        self.files().is_empty()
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

impl AutostartFiles for MemoryFiles {
    fn read(&self, file: &Path) -> io::Result<Option<String>> {
        self.check()?;
        Ok(self.get(file))
    }

    fn write(&self, file: &Path, contents: &str) -> io::Result<()> {
        self.check()?;
        self.put(file, contents);
        Ok(())
    }

    fn remove(&self, file: &Path) -> io::Result<()> {
        self.check()?;
        self.files().remove(file);
        Ok(())
    }
}
