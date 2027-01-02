use std::fmt;

use schemars::JsonSchema;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use super::job::JobView;
use super::plugin_values::ExtensionValues;
use super::request::OptionsChange;

mod options;

pub use options::AddOptions;

pub const MAX_ADD_ROWS: usize = 10_000;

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
/// given twice in one call counts once under every rule; the later rows are
/// named in the result's `repeats`.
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
/// views it lists: about 30 bytes an added or skipped job, for `ids` and
/// `skippedIds`.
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
    /// The id of every existing job `onDuplicate: "skip"` left in place,
    /// in the order of `inputs`, even past the list cap on `skipped`.
    /// Absent when none.
    #[serde(rename = "skippedIds", default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_ids: Vec<String>,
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
    /// The rows left out as a repeat of an earlier row of the same call,
    /// each with that row's index, sorted by `index`, under every
    /// `onDuplicate` rule. A row that repeats an existing job instead
    /// follows the rule, as `skipped` or a new job. Absent when none.
    #[serde(rename = "repeats", default, skip_serializing_if = "Vec::is_empty")]
    pub repeats: Vec<Repeat>,
}

/// A row left out as a repeat of an earlier row of the same call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Repeat {
    /// Its index in `inputs`.
    pub index: u32,
    /// The earlier row in the same call that it repeats.
    pub of: u32,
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
