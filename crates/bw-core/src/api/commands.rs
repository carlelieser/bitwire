//! Wire types of the job commands beyond add, pause, resume, and remove,
//! and of what `job.get` can include for the detail pane.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::request::{CredentialsParams, OptionsChange, RequestHeader};
use super::select::Selection;
use crate::path::ConflictPolicy;
use crate::request::Secret;

/// `job.get`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetParams {
    pub id: String,
    /// Extra parts of the job to return.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<Include>,
    /// With `include: ["log"]`: only entries whose `seq` is greater.
    #[serde(default, rename = "logAfter", skip_serializing_if = "Option::is_none")]
    pub log_after: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Include {
    /// The byte ranges written.
    Segments,
    /// The running connections.
    Connections,
    /// What the job's requests carry, without a secret value.
    Request,
    /// The job's stored events, oldest first.
    Log,
}

/// The bytes of a job's file that are written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SegmentsView {
    /// Absent while the size is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// `[start, end)` pairs, in order, not touching.
    pub complete: Vec<[u64; 2]>,
    /// `[start, end)` of blocks whose bytes failed a per-chunk checksum and
    /// are not written again yet, in order, not touching; never complete.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<[u64; 2]>,
    /// Present when the exact ranges were more than 4,096 a list: both are
    /// read in cells of this many bytes, a cell complete only when all of
    /// it is and failed when any of it is.
    #[serde(default, rename = "cellBytes", skip_serializing_if = "Option::is_none")]
    pub cell_bytes: Option<u64>,
}

/// Where a connection is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    /// Requested, and no byte has arrived yet.
    Connecting,
    Downloading,
    /// Open, and nothing has arrived for `connections.stall_after`.
    Stalled,
    /// Its range waits out a backoff; its speed is 0.
    Retrying,
}

/// One connection, open or waiting to retry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionView {
    pub status: ConnectionStatus,
    /// The host it fetches from, with the port when not the scheme's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// `[start, end)` of the bytes it has still to fetch.
    pub remaining: [u64; 2],
    pub bytes_per_second: u64,
    /// It races another connection over the same range.
    pub is_racer: bool,
    /// How often its range was retried after a failure, since it last made
    /// progress.
    pub retries: u32,
}

/// `job.update`: absent fields stay as they are. Request options and the
/// connection limit apply from the job's next attempt; a running one keeps
/// what it started with. The download limit applies at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateParams {
    pub id: String,
    /// The file's name in its folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Absolute folder; the partial file moves there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// Queue id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<String>,
    /// A category's id, set by hand, or `null` for the one the job's name
    /// and media type give. The only change a finished job takes.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub category: Option<Option<String>>,
    /// The file's checksum, written as in `job.add`, or `null` to remove it.
    /// Replaces the one given before; checksums from the server stay.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub checksum: Option<Option<String>>,
    /// 1 to 32 concurrent range requests, or `null` for `connections.per_job`.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub max_connections: Option<Option<u16>>,
    /// 1,000 to 100,000,000,000 bytes per second, or `null` to remove the
    /// job's own limit. Applies to a running download at once.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub download_limit: Option<Option<u64>>,
    /// Replaces the job's extra headers; an empty list removes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<Vec<RequestHeader>>,
    /// Replaces the `Cookie` value, or `null` to remove it.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub cookies: Option<Option<Secret>>,
    /// Replaces the user agent, or `null` for Bitwire's own.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub user_agent: Option<Option<String>>,
    /// Replaces the referrer, or `null` to send none.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub referrer: Option<Option<Secret>>,
    /// What the job does when a file already has its name; `overwrite`
    /// needs the job's name to be known, or `name` in the same update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictPolicy>,
    /// Replaces the credentials, or `null` to remove them.
    #[serde(
        default,
        deserialize_with = "super::queue::present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub credentials: Option<Option<CredentialsParams>>,
}

impl UpdateParams {
    /// The request options and limits the update changes.
    pub fn options(&self) -> OptionsChange {
        OptionsChange {
            max_connections: self.max_connections,
            download_limit: self.download_limit,
            headers: self.headers.clone(),
            cookies: self.cookies.clone(),
            user_agent: self.user_agent.clone(),
            referrer: self.referrer.clone(),
            conflict: self.conflict,
            private: None,
            credentials: self.credentials.clone(),
        }
    }
}

/// `job.retry`: queues failed jobs again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RetryParams {
    #[serde(flatten)]
    pub jobs: Selection,
    /// Drops the bytes already fetched and starts over (Re-download).
    #[serde(default)]
    pub is_restart: bool,
}

/// `job.refreshSource`: a new link for a failed job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RefreshParams {
    pub id: String,
    /// The URL that replaces the expired one.
    pub input: String,
}

/// Where `job.move` puts jobs among the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Top,
    Bottom,
}
