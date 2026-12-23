//! Reads one TOML table key by key, remembering which keys were read, so
//! a key the format does not define is refused by name.

use std::cell::RefCell;

use toml::{Table, Value};

use super::error::{ManifestError, ManifestErrorKind};

/// The longest string value the manifest may hold.
pub const MAX_STRING_BYTES: usize = 1024;
/// The most items any list in the manifest may hold.
pub const MAX_ITEMS: usize = 64;

pub(crate) struct Section<'a> {
    path: String,
    table: &'a Table,
    read: RefCell<Vec<&'a str>>,
}

impl<'a> Section<'a> {
    pub(crate) fn new(path: impl Into<String>, table: &'a Table) -> Self {
        Self {
            path: path.into(),
            table,
            read: RefCell::new(Vec::new()),
        }
    }

    /// The path of `key` in this table, as errors name it.
    pub(crate) fn path_of(&self, key: &str) -> String {
        if self.path.is_empty() {
            return key.to_owned();
        }
        format!("{}.{key}", self.path)
    }

    pub(crate) fn error(
        &self,
        kind: ManifestErrorKind,
        key: &str,
        reason: impl Into<String>,
    ) -> ManifestError {
        ManifestError::new(kind, self.path_of(key), reason)
    }

    pub(crate) fn value(&self, key: &str) -> Option<&'a Value> {
        let (name, value) = self.table.get_key_value(key)?;
        self.read.borrow_mut().push(name.as_str());
        Some(value)
    }

    pub(crate) fn string(&self, key: &str) -> Result<Option<&'a str>, ManifestError> {
        let Some(value) = self.value(key) else {
            return Ok(None);
        };
        let text = value
            .as_str()
            .ok_or_else(|| self.error(ManifestErrorKind::WrongType, key, "must be a string"))?;
        check_length(text, || self.path_of(key))?;
        Ok(Some(text))
    }

    pub(crate) fn required_string(&self, key: &str) -> Result<&'a str, ManifestError> {
        self.string(key)?
            .ok_or_else(|| self.error(ManifestErrorKind::MissingKey, key, "is required"))
    }

    pub(crate) fn bool(&self, key: &str) -> Result<Option<bool>, ManifestError> {
        let Some(value) = self.value(key) else {
            return Ok(None);
        };
        value
            .as_bool()
            .map(Some)
            .ok_or_else(|| self.error(ManifestErrorKind::WrongType, key, "must be true or false"))
    }

    pub(crate) fn integer(&self, key: &str) -> Result<Option<i64>, ManifestError> {
        let Some(value) = self.value(key) else {
            return Ok(None);
        };
        value
            .as_integer()
            .map(Some)
            .ok_or_else(|| self.error(ManifestErrorKind::WrongType, key, "must be an integer"))
    }

    /// A list of strings, each checked for length; absent reads as empty.
    pub(crate) fn strings(&self, key: &str) -> Result<Vec<&'a str>, ManifestError> {
        let Some(value) = self.value(key) else {
            return Ok(Vec::new());
        };
        let wrong = || self.error(ManifestErrorKind::WrongType, key, "must be a list of strings");
        let items = value.as_array().ok_or_else(wrong)?;
        if items.len() > MAX_ITEMS {
            let reason = format!("holds more than {MAX_ITEMS} items");
            return Err(self.error(ManifestErrorKind::TooLong, key, reason));
        }
        items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let text = item.as_str().ok_or_else(wrong)?;
                check_length(text, || format!("{}[{index}]", self.path_of(key)))?;
                Ok(text)
            })
            .collect()
    }

    pub(crate) fn table(&self, key: &str) -> Result<Option<Section<'a>>, ManifestError> {
        let Some(value) = self.value(key) else {
            return Ok(None);
        };
        let table = value
            .as_table()
            .ok_or_else(|| self.error(ManifestErrorKind::WrongType, key, "must be a table"))?;
        Ok(Some(Section::new(self.path_of(key), table)))
    }

    /// Refuses the first key that was never read.
    pub(crate) fn finish(self) -> Result<(), ManifestError> {
        let read = self.read.borrow();
        match self.table.keys().find(|key| !read.contains(&key.as_str())) {
            Some(key) => Err(self.error(ManifestErrorKind::UnknownKey, key, "is not a manifest key")),
            None => Ok(()),
        }
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &'a String> {
        self.table.keys()
    }
}

fn check_length(text: &str, path: impl FnOnce() -> String) -> Result<(), ManifestError> {
    if text.len() <= MAX_STRING_BYTES {
        return Ok(());
    }
    let reason = format!("is longer than {MAX_STRING_BYTES} bytes");
    Err(ManifestError::new(ManifestErrorKind::TooLong, path(), reason))
}
