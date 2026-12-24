//! Wire types of `job.add`.

use std::fmt;

use schemars::JsonSchema;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use super::job::JobView;
use super::plugin_values::ExtensionValues;
use super::request::{CredentialsParams, OptionsChange, RequestHeader, RequestParams};
use crate::path::ConflictPolicy;
use crate::request::Secret;

/// The most inputs one `job.add` takes (ARCHITECTURE §9.2).
pub const MAX_ADD_ROWS: usize = 10_000;

/// `job.add`. The whole call is one message, at most 16 MiB.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddParams {
    /// URLs, magnet links, or absolute file paths, one job each; an entry
    /// also gives that job's name or checksum. At most 10,000; more is
    /// refused with `data.maxRows`, and nothing is added.
    pub inputs: Vec<AddInput>,
    #[serde(default)]
    pub options: AddOptions,
    #[serde(default)]
    pub on_duplicate: OnDuplicate,
}

/// One input of `job.add`: the input alone, or with options of its own.
/// An entry is read field by field, so a refusal names the path inside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum AddInput {
    Input(String),
    Entry(Box<AddEntry>),
}

impl<'de> Deserialize<'de> for AddInput {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(InputVisitor)
    }
}

struct InputVisitor;

impl<'de> Visitor<'de> for InputVisitor {
    type Value = AddInput;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an input or an entry with one")
    }

    fn visit_str<E: de::Error>(self, input: &str) -> Result<AddInput, E> {
        Ok(AddInput::Input(input.to_owned()))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<AddInput, A::Error> {
        AddEntry::deserialize(de::value::MapAccessDeserializer::new(map))
            .map(|entry| AddInput::Entry(Box::new(entry)))
    }
}

impl AddInput {
    pub fn input(&self) -> &str {
        match self {
            Self::Input(input) => input,
            Self::Entry(entry) => &entry.input,
        }
    }

    /// The options the input gives its own job, if any.
    pub fn own_options(&self) -> Option<&OptionsChange> {
        match self {
            Self::Input(_) => None,
            Self::Entry(entry) => entry.options.as_ref(),
        }
    }
}

impl From<&str> for AddInput {
    fn from(input: &str) -> Self {
        Self::Input(input.to_owned())
    }
}

/// An input with the options only its own job takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddEntry {
    pub input: String,
    /// The file's name, instead of the one the server suggests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `algorithm:hex`, or bare hex named by its length: 32 digits MD5, 40
    /// SHA-1, 64 SHA-256, 128 SHA-512. BLAKE3 needs its prefix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
    /// Its category's id, in place of the shared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Request options and connection limit for this job alone, each in
    /// place of the shared one of the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<OptionsChange>,
    /// A checksum `job.probe` found published next to the URL, written as
    /// `checksum` is; kept with the sidecar file as its origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_checksum: Option<String>,
    /// The add dialog's answers for the resolver `job.probe` named, keyed
    /// `plugin:<id>/<name>` (PLUGINS §7.5). Stored sealed; only that
    /// resolver reads them, and answers for another reach no plugin.
    #[serde(default, skip_serializing_if = "ExtensionValues::is_empty")]
    pub answers: ExtensionValues,
    /// Options for its `resource` and `job` steps, by step, laid over the
    /// options its rule's step carries. Stored sealed.
    #[serde(default, skip_serializing_if = "ExtensionValues::is_empty")]
    pub step_options: ExtensionValues,
    /// The media type its probe found: advice the rules are judged on
    /// (FEATURES F-3.6 "Facts at the add").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// The name its probe found, as advice like `mime`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_name: Option<String>,
    /// The size its probe found, in bytes, as advice like `mime`. Anything
    /// but an unsigned integer is refused with `data.path` at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<u64>")]
    pub size: Option<serde_json::Value>,
    /// 128 random bits as 32 hex digits, new for each row. A job that holds
    /// it answers the row as the same add, when the row is the one that
    /// added it, and refuses it with `data.field: "key"` when it is not.
    /// Free again once its job is forgotten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// How the jobs of one `job.add` begin (ARCHITECTURE §9.2). The jobs are
/// stored in this state in the add's own write, so a job added paused never
/// starts, however soon its queue has a slot. From v0.2, **Start at…**
/// adds a value here, `{ "at": seconds }`, by the same seam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AddStart {
    /// Queued: its queue starts it when it has a slot.
    #[default]
    Queued,
    /// Paused by the person, until resumed.
    Paused,
}

impl AddStart {
    pub fn is_queued(&self) -> bool {
        *self == Self::Queued
    }
}

/// What `job.add` does with an input an existing job already has. An input
/// given twice in one call counts once, except with `add`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum OnDuplicate {
    /// Adds nothing and fails with `duplicate` and that job's `jobId`.
    #[default]
    Error,
    /// Adds it again.
    Add,
    /// Leaves it out, and lists the existing job in `skipped`.
    Skip,
    /// Removes the existing job and adds it again. A finished file stays.
    Replace,
}

/// `job.add`'s result. Its size does not grow with the jobs past the
/// views it lists: about 30 bytes an added job, for `ids`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddResult {
    /// The first added jobs, in the order of `inputs`, as every result
    /// lists ([`listing`](super::listing)): at most 1,000, and fewer when
    /// their views would pass 4 MiB.
    pub jobs: Vec<JobView>,
    /// How many jobs were added.
    #[serde(rename = "addedCount", default)]
    pub added_count: u64,
    /// The id of every added job, in the order of `inputs`.
    #[serde(default)]
    pub ids: Vec<String>,
    /// The first existing jobs `onDuplicate: "skip"` left in place, listed
    /// as `jobs` is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<JobView>,
    /// How many existing jobs `onDuplicate: "skip"` left in place.
    #[serde(rename = "skippedCount", default)]
    pub skipped_count: u64,
    /// The indices in `inputs` of the inputs left out as duplicates that
    /// carried request options, shared or their own, which no job took:
    /// the existing job keeps its own. Absent when none.
    #[serde(
        rename = "requestOptionsNotApplied",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub request_options_not_applied: Vec<u32>,
    /// The inputs that added no job, each with why. Absent when none.
    #[serde(rename = "notAdded", default, skip_serializing_if = "Vec::is_empty")]
    pub not_added: Vec<NotAdded>,
    /// The inputs whose key a job already held for the same row, each with
    /// that job's id: the same add, sent again, which added nothing. Absent
    /// when none.
    #[serde(rename = "sameAdd", default, skip_serializing_if = "Vec::is_empty")]
    pub same_add: Vec<SameAdd>,
}

/// An input answered with the job its key already added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SameAdd {
    /// Its index in `inputs`.
    pub index: u32,
    /// The job's id.
    pub id: String,
}

/// An input `job.add` added no job for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotAdded {
    /// Its index in `inputs`.
    pub index: u32,
    pub reason: NotAddedReason,
}

/// Why an input added no job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NotAddedReason {
    /// The entry's own name is a file's, and its policy is `skip`.
    FileExists,
}

/// Options shared by every input of one `job.add`. The request options are
/// stored encrypted; no result reports a header or cookie value. Cookies
/// and headers go only to each input's own origin (scheme, host, and port).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddOptions {
    /// How every job of the call begins; `queued` when absent.
    #[serde(default, skip_serializing_if = "AddStart::is_queued")]
    pub start: AddStart,
    /// Absolute folder for the files; defaults to the queue's, then the
    /// category's while `storage.sort_by_category` is on, then
    /// `storage.default_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// Queue id; defaults to the default queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    /// What each job does when a file already has its name, in place of
    /// `storage.conflict`; `overwrite` needs the entry's own `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictPolicy>,
    /// A category's id, set by hand, so the name and media type no longer
    /// change it; absent takes the one they give.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Concurrent range requests for each job, 1 to 32, in place of
    /// `connections.per_job`; the per-host and total caps still apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_connections: Option<u16>,
    /// Bytes per second each job downloads at most, 1,000 to
    /// 100,000,000,000, under its queue's and the engine's limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_limit: Option<u64>,
    /// Each job is a private download (FEATURES F-7.3); `false` when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Extra request headers, in order; a name may repeat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<RequestHeader>,
    /// The `Cookie` header's value, such as `session=abc; theme=dark`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cookies: Option<Secret>,
    /// Replaces Bitwire's own `User-Agent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// An `http` or `https` URL sent as `Referer`, without its fragment.
    /// It can name a private page, so it is a secret like the cookies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer: Option<Secret>,
    /// How each job signs in when its server asks; only when every input
    /// that takes them shares one origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credentials: Option<CredentialsParams>,
    /// Options for the call's `batch` steps, by step (PLUGINS §5.3): one
    /// set for the batch, kept sealed by every job of the call.
    #[serde(default, skip_serializing_if = "ExtensionValues::is_empty")]
    pub step_options: ExtensionValues,
}

impl AddOptions {
    /// The request options alone.
    pub fn request(&self) -> RequestParams {
        RequestParams {
            headers: self.headers.clone(),
            cookies: self.cookies.clone(),
            user_agent: self.user_agent.clone(),
            referrer: self.referrer.clone(),
            credentials: self.credentials.clone(),
        }
    }
}
