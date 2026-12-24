//! How long the text a job holds may be (ARCHITECTURE §9.2), so that one
//! job's view always fits a message with room to spare. Every text is
//! bounded where it enters the engine: [`check`] refuses a longer link,
//! host, or folder a person or a client gave, before anything is stored;
//! [`cut_owned`] cuts what a server or the system produced, and the cut is
//! recorded. [`cut`] remains for a view of a job stored before the bounds.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use url::Url;

use crate::filename::{MAX_NAME_BYTES, cut_to};
use crate::locator::Locator;

/// The most bytes a job's link, magnet link, or file path may hold.
pub const MAX_INPUT_BYTES: usize = 64 * 1024;
/// The most bytes a job's folder may hold.
pub const MAX_DIRECTORY_BYTES: usize = 32 * 1024;
/// The most bytes of a failed job's message a view shows: room for the
/// link it may quote, and more.
pub const MAX_MESSAGE_BYTES: usize = MAX_INPUT_BYTES + 8 * 1024;
/// The most bytes of a media type, or of a full volume's name, a view shows.
pub const MAX_LABEL_BYTES: usize = 1024;
/// The most bytes of a host name: a longer one has no DNS name (RFC 1035
/// §3.1: 255 octets on the wire, 253 as text), so it cannot resolve.
pub const MAX_HOST_BYTES: usize = 253;
/// The most bytes of an origin the engine shows: `https://`, a host, and
/// `:65535`.
pub const MAX_ORIGIN_BYTES: usize = "https://".len() + MAX_HOST_BYTES + ":65535".len();

/// The most bytes one job's view, without the parts `job.get` includes,
/// takes as JSON. Each text above is at most six times its bytes once
/// escaped, a control character at the worst; with the name's 255 bytes,
/// the realm's 128 characters, and a few checksums of at most 64 bytes
/// each, a view stays under 1,040 KiB, so a listing of 4 MiB holds at least
/// three, and a message of 16 MiB twelve.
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
    /// Its name in params and in a view's `cut`.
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

    /// The most bytes the text may hold.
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
    /// Names `text` when `is_cut`, unless it is named already.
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

    /// The names, in the order they were noted.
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

/// A text longer than its bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLong {
    pub text: JobText,
    /// How many bytes it held.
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

/// Refuses `value` when it is longer than `text` may be.
pub fn check(text: JobText, value: &str) -> Result<(), TooLong> {
    let bytes = value.len();
    if bytes <= text.max_bytes() {
        return Ok(());
    }
    Err(TooLong { text, bytes })
}

/// Refuses a link whose text, as a view shows it, is longer than a job's
/// may be, or whose host no name lookup can resolve.
pub fn check_input(input: &Locator) -> Result<(), TooLong> {
    check(JobText::Input, &input.to_string())?;
    match input {
        Locator::Url(url) => check_host(url),
        _ => Ok(()),
    }
}

/// Refuses a URL whose host is longer than any name can be.
pub fn check_host(url: &Url) -> Result<(), TooLong> {
    check(JobText::Host, url.host_str().unwrap_or_default())
}

/// `value` within its bound, cut at a character, and whether it was cut.
pub fn cut(text: JobText, value: &str) -> (&str, bool) {
    let kept = cut_to(value, text.max_bytes());
    (kept, kept.len() < value.len())
}

/// `value` within its bound, cut at a character, and whether it was cut:
/// what a server or the system gave, as the engine keeps it.
pub fn cut_owned(text: JobText, mut value: String) -> (String, bool) {
    let kept = cut_to(&value, text.max_bytes()).len();
    let is_cut = kept < value.len();
    value.truncate(kept);
    (value, is_cut)
}
