//! Parameters and results of the `job.*` methods other than `job.add`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{JobState, JobView};
use crate::api::commands::Edge;
use crate::api::request::RequestParams;
use crate::api::select::{Selection, Skips};
use crate::ports::Probe;
use crate::sidecar::Published;
use crate::text_bounds::{CutTexts, JobText, cut_owned};

/// The most jobs one `job.list` page holds.
pub const MAX_PAGE: u32 = 1_000;
pub const DEFAULT_PAGE: u32 = 100;
/// The most jobs `job.list`'s `ids` names.
pub const MAX_IDS: usize = 1_000;

/// `job.move`: moves jobs to another queue, among the others, or both;
/// moves none when an id is unknown. The jobs keep their order among
/// themselves. Without `to` or `before`, jobs that change queue go last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MoveParams {
    #[serde(flatten)]
    pub jobs: Selection,
    /// Queue id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    /// First or last of their queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Edge>,
    /// Just before this job; not with `to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
}

/// Results that list the jobs a command changed: `job.pause`,
/// `job.resume`, `job.move`, `job.retry`, `engine.pauseAll`,
/// `engine.resumeAll`. Its size does not grow with the jobs past what it
/// lists ([`listing`](crate::api::listing)).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobsResult {
    /// The first changed jobs, in the order they changed: at most 1,000,
    /// and fewer when their views would pass 4 MiB.
    pub jobs: Vec<JobView>,
    /// How many jobs the command changed.
    #[serde(default)]
    pub changed_count: u64,
    /// The ids of the first 100,000 changed jobs, in the same order; every
    /// one while `changedCount` is no more.
    #[serde(default)]
    pub ids: Vec<String>,
    #[serde(flatten)]
    pub skips: Skips,
}

/// `job.list`'s order: by `by`, then by id, both in `direction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListSort {
    pub by: SortField,
    pub direction: SortDirection,
}

/// What `job.list` answers with besides its cursor and total.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ListFields {
    /// Only the ids of the page's jobs, in its order.
    Ids,
    /// The page's jobs, each with `idPrefixLength`.
    WithPrefix,
}

/// What `job.list` sorts by (FEATURES §5 "Sorting and order").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SortField {
    /// The time added.
    Added,
    /// The name ignoring case and accents, then by code point.
    Name,
    /// The total size; an unknown size comes before every known one.
    Size,
    /// Where the state comes in a job's life: queued first, complete last.
    State,
    /// What the job's checksums found: a mismatch, unverified, verified,
    /// then none.
    Checksum,
    /// The place in the queues' order, as `position`: a queue starts its
    /// lowest first.
    Position,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// `job.list`: jobs oldest first, a page at a time; with filters, only
/// the jobs that match every one given (FEATURES F-3.4).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ListParams {
    /// 1 to 1,000; defaults to 100. A page of jobs may hold fewer, when
    /// their views would pass the listing's bytes, and still give
    /// `nextCursor` (ARCHITECTURE §9.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `nextCursor` from the previous page of the same order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// The order; by id, so oldest first, when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<ListSort>,
    /// `ids` to answer with the page's job ids instead of its jobs, paged
    /// by the same cursor; `withPrefix` to answer with its jobs, each with
    /// `idPrefixLength`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<ListFields>,
    /// Only these jobs, by id; 1 to 1,000 of them. An id of no job, as of
    /// one removed, matches none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
    /// Only jobs whose id starts with this: 4 to 26 characters of Crockford
    /// base32, in either case, so no `I`, `L`, `O`, or `U`. Every job
    /// matches, in any state and in the history.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_prefix: Option<String>,
    /// Only jobs with a word starting with every word of this, ignoring
    /// case and accents (FEATURES F-3.4): words of the name, of the URL
    /// decoded with its host in Unicode, or of the file's path. A word is
    /// a run of letters, digits, and marks, and a run of a script written
    /// without spaces matches any stretch of it; everything else separates
    /// words and means nothing more, so a query without words lists no
    /// jobs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Only jobs in one of these states; at least one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub states: Option<Vec<JobState>>,
    /// Only jobs in this queue, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    /// Only jobs added at or after this, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_since: Option<i64>,
    /// Only jobs added before this, in Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_before: Option<i64>,
    /// Only jobs of at least this many bytes in all; leaves out jobs of
    /// unknown size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_size: Option<u64>,
    /// Only jobs of at most this many bytes in all; leaves out jobs of
    /// unknown size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_size: Option<u64>,
    /// Only jobs in this category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListResult {
    /// Empty when `fields` is `ids`.
    pub jobs: Vec<JobView>,
    /// With `fields` `ids`, the page's job ids, in its order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
    /// Absent on the last page; present whenever more follow, however
    /// many jobs this page holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// How many jobs the query and filters match in all; on the first
    /// page only, the one asked for without a cursor, and never beside
    /// `ids`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
}

/// `job.probe`: what a download of `input` would be, without adding it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProbeParams {
    pub input: String,
    /// What the probe sends, checked and sent as `job.add` would; never stored.
    #[serde(default)]
    pub options: RequestParams,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Whether the download can resume and run segmented.
    pub has_ranges: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// A checksum found in a sidecar file next to the URL; looked for only
    /// while `checksum.sidecar_discovery` is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_checksum: Option<PublishedChecksum>,
    /// The texts the server gave past their bound, cut: `name`, `mime`.
    #[serde(default, skip_serializing_if = "CutTexts::is_empty")]
    pub cut: CutTexts,
}

/// A checksum published next to a download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PublishedChecksum {
    /// `algorithm:hex`, as `job.add` takes it in `publishedChecksum`.
    pub checksum: String,
    /// The sidecar file it was read from.
    pub url: String,
}

impl From<&Published> for PublishedChecksum {
    fn from(published: &Published) -> Self {
        let checksum = &published.checksum;
        Self {
            checksum: format!("{}:{}", checksum.algorithm, checksum.expected.to_hex()),
            url: published.url.to_string(),
        }
    }
}

impl From<&Probe> for ProbeResult {
    fn from(probe: &Probe) -> Self {
        let mut cut = CutTexts::default();
        let mut bounded = |text: JobText, value: String| {
            let (kept, is_cut) = cut_owned(text, value);
            cut.note(text, is_cut);
            kept
        };
        let suggested_name = probe
            .suggested_name
            .clone()
            .map(|name| bounded(JobText::Name, name));
        let mime = probe
            .mime
            .as_ref()
            .map(|mime| bounded(JobText::Mime, mime.to_string()));
        Self {
            size: probe.size,
            has_ranges: probe.has_ranges,
            suggested_name,
            mime,
            published_checksum: None,
            cut,
        }
    }
}
