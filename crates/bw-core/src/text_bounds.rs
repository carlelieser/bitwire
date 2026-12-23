//! How long the text a job holds may be (ARCHITECTURE §9.2), so that one
//! job's view always fits a message with room to spare. [`check`] refuses
//! a longer link or folder before anything is stored, wherever it comes
//! from; [`cut`] shortens, for a view, what a job stored before the bounds
//! and what the engine or a server wrote, which nothing refused.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::filename::cut_to;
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
}

impl JobText {
    /// Its name in params and in a view's `truncated`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Directory => "directory",
            Self::ErrorMessage => "errorMessage",
            Self::Mime => "mime",
            Self::DiskFullVolume => "diskFullVolume",
        }
    }

    /// The most bytes the text may hold.
    pub fn max_bytes(self) -> usize {
        match self {
            Self::Input => MAX_INPUT_BYTES,
            Self::Directory => MAX_DIRECTORY_BYTES,
            Self::ErrorMessage => MAX_MESSAGE_BYTES,
            Self::Mime | Self::DiskFullVolume => MAX_LABEL_BYTES,
        }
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

/// Refuses a link whose text, as a view shows it, is longer than a job's may be.
pub fn check_input(input: &Locator) -> Result<(), TooLong> {
    check(JobText::Input, &input.to_string())
}

/// `value` within its bound, cut at a character, and whether it was cut.
pub fn cut(text: JobText, value: &str) -> (&str, bool) {
    let kept = cut_to(value, text.max_bytes());
    (kept, kept.len() < value.len())
}
