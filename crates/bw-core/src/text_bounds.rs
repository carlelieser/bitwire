//! [`check`] refuses longer text a person gave; [`cut_owned`] cuts what a
//! server produced and records the cut.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use url::Url;

use crate::filename::{MAX_NAME_BYTES, cut_to};
use crate::locator::Locator;

pub const MAX_INPUT_BYTES: usize = 64 * 1024;
pub const MAX_DIRECTORY_BYTES: usize = 32 * 1024;
pub const MAX_MESSAGE_BYTES: usize = MAX_INPUT_BYTES + 8 * 1024;
pub const MAX_LABEL_BYTES: usize = 1024;
/// A longer one cannot resolve (RFC 1035 §3.1).
pub const MAX_HOST_BYTES: usize = 253;
pub const MAX_ORIGIN_BYTES: usize = "https://".len() + MAX_HOST_BYTES + ":65535".len();

/// Escaped, a view stays under 1,040 KiB, so a 4 MiB listing holds at least
/// three.
pub const MAX_VIEW_BYTES: usize = 1_280 * 1024;

/// A text of a job that has a bound, as a view and a refusal name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum JobText {
    /// The link, magnet link, or file the job was added with.
    Input,
    /// The folder its files go to.
    Directory,
    /// What the engine said about a failure.
    ErrorMessage,
    /// The media type the source reported.
    Mime,
    /// The name of the volume a `disk_full` pause found full.
    DiskFullVolume,
    /// The host of a link, which a refusal names.
    Host,
    /// A file name a server suggested.
    Name,
    /// An origin: the one that asked a failed job for a sign-in, or where a
    /// redirect in its log went.
    Origin,
}

impl JobText {
    pub fn name(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Directory => "directory",
            Self::ErrorMessage => "errorMessage",
            Self::Mime => "mime",
            Self::DiskFullVolume => "diskFullVolume",
            Self::Host => "host",
            Self::Name => "name",
            Self::Origin => "origin",
        }
    }

    pub fn max_bytes(self) -> usize {
        match self {
            Self::Input => MAX_INPUT_BYTES,
            Self::Directory => MAX_DIRECTORY_BYTES,
            Self::ErrorMessage => MAX_MESSAGE_BYTES,
            Self::Mime | Self::DiskFullVolume => MAX_LABEL_BYTES,
            Self::Host => MAX_HOST_BYTES,
            Self::Name => MAX_NAME_BYTES,
            Self::Origin => MAX_ORIGIN_BYTES,
        }
    }
}

/// The names of the texts cut to their bound, each once: the `cut` member
/// of a job's view, of a probe's reply, and of a job's stored options. A
/// name this version does not know is left out as it is read, as the text
/// it named is one this version never shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct CutTexts(Vec<JobText>);

impl CutTexts {
    pub fn note(&mut self, text: JobText, is_cut: bool) {
        if is_cut && !self.contains(text) {
            self.0.push(text);
        }
    }

    pub fn contains(&self, text: JobText) -> bool {
        self.0.contains(&text)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn names(&self) -> &[JobText] {
        &self.0
    }
}

impl<'de> Deserialize<'de> for CutTexts {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Name {
            Known(JobText),
            Unknown(serde::de::IgnoredAny),
        }
        let names = Vec::<Name>::deserialize(deserializer)?;
        let known = names.into_iter().filter_map(|name| match name {
            Name::Known(text) => Some(text),
            Name::Unknown(_) => None,
        });
        Ok(Self(known.collect()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLong {
    pub text: JobText,
    pub bytes: usize,
}

impl TooLong {
    pub fn max_bytes(self) -> usize {
        self.text.max_bytes()
    }
}

impl std::fmt::Display for TooLong {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.text {
            JobText::Input => "the link",
            JobText::Directory => "the folder",
            JobText::ErrorMessage => "the message",
            JobText::Mime => "the media type",
            JobText::DiskFullVolume => "the volume's name",
            JobText::Host => {
                return write!(
                    formatter,
                    "the link's host may hold at most {MAX_HOST_BYTES} bytes"
                );
            }
            JobText::Origin => "the origin",
            JobText::Name => "the name",
        };
        write!(
            formatter,
            "{what} may hold at most {} KiB",
            self.max_bytes() / 1024
        )
    }
}

impl std::error::Error for TooLong {}

pub fn check(text: JobText, value: &str) -> Result<(), TooLong> {
    let bytes = value.len();
    if bytes <= text.max_bytes() {
        return Ok(());
    }
    Err(TooLong { text, bytes })
}

pub fn check_input(input: &Locator) -> Result<(), TooLong> {
    check(JobText::Input, &input.to_string())?;
    match input {
        Locator::Url(url) => check_host(url),
        _ => Ok(()),
    }
}

pub fn check_host(url: &Url) -> Result<(), TooLong> {
    check(JobText::Host, url.host_str().unwrap_or_default())
}

pub fn cut(text: JobText, value: &str) -> (&str, bool) {
    let kept = cut_to(value, text.max_bytes());
    (kept, kept.len() < value.len())
}

pub fn cut_owned(text: JobText, mut value: String) -> (String, bool) {
    let kept = cut_to(&value, text.max_bytes()).len();
    let is_cut = kept < value.len();
    value.truncate(kept);
    (value, is_cut)
}
