//! A text a server or the system gave a job, held within its bound
//! (ARCHITECTURE §9.2). Its fields are private and [`Bounded::cut`] is the
//! only way to make one, so a stored field of this type is never past
//! `MAX` bytes whatever path wrote it, and a write path that forgets the
//! bound does not compile. It remembers whether it was cut.

use std::borrow::Cow;
use std::fmt;
use std::ops::Deref;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::filename::cut_to;
use crate::text_bounds::{MAX_LABEL_BYTES, MAX_MESSAGE_BYTES, MAX_ORIGIN_BYTES};

/// A failure's reason, as a job or its log keeps it.
pub type Message = Bounded<MAX_MESSAGE_BYTES>;
/// A media type, or a full volume's name.
pub type Label = Bounded<MAX_LABEL_BYTES>;
/// An origin a server answered from or asked for credentials at.
pub type OriginText = Bounded<MAX_ORIGIN_BYTES>;

/// A text of at most `MAX` bytes, cut at a character when it was longer.
/// It is sent and stored as the text alone; one read back is cut again,
/// so a row stored before the bounds is within them once read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bounded<const MAX: usize> {
    text: String,
    is_cut: bool,
}

impl<const MAX: usize> Bounded<MAX> {
    /// `value` cut at a character to `MAX` bytes.
    pub fn cut(value: impl Into<String>) -> Self {
        let mut text = value.into();
        let kept = cut_to(&text, MAX).len();
        let is_cut = kept < text.len();
        text.truncate(kept);
        Self { text, is_cut }
    }

    /// Marks the text cut when `was_cut`: a store's record that it was cut
    /// as it was stored, read back with the text.
    pub fn mark(&mut self, was_cut: bool) {
        self.is_cut |= was_cut;
    }

    pub fn into_string(self) -> String {
        self.text
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether the text it was made from was longer than `MAX` bytes.
    pub fn is_cut(&self) -> bool {
        self.is_cut
    }
}

impl<const MAX: usize> Deref for Bounded<MAX> {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl<const MAX: usize> fmt::Display for Bounded<MAX> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

impl<const MAX: usize> PartialEq<str> for Bounded<MAX> {
    fn eq(&self, other: &str) -> bool {
        self.text == other
    }
}

impl<const MAX: usize> PartialEq<String> for Bounded<MAX> {
    fn eq(&self, other: &String) -> bool {
        self.text == *other
    }
}

impl<const MAX: usize> PartialEq<&str> for Bounded<MAX> {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

impl<const MAX: usize> Serialize for Bounded<MAX> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

impl<'de, const MAX: usize> Deserialize<'de> for Bounded<MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::cut)
    }
}

impl<const MAX: usize> JsonSchema for Bounded<MAX> {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        String::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        String::json_schema(generator)
    }
}
