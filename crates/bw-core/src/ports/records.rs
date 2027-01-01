use std::fmt;
use std::path::PathBuf;

use crate::bounded::{Bounded, Label, Message};
use crate::category::FolderKept;
use crate::checksum::Checksum;
use crate::ids::{JobId, QueueId, ResourceId};
use crate::job::{JobErrorKind, State};
use crate::locator::Locator;
use crate::log::LoggedEntry;
use crate::ports::{AdapterFailure, AuthChallenge, FailureDetail, JobConflict};
use crate::response::ProbeResponse;
use crate::text_bounds::{CutTexts, JobText};
use crate::time::Timestamp;
use crate::torrent::{Seeding, SwarmOptions, TorrentProgress, TorrentRecord};
use crate::validator::Validator;

/// `Debug` shows only the lengths.
#[derive(Clone, PartialEq, Eq)]
pub struct SealedContext {
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

impl fmt::Debug for SealedContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SealedContext({} byte nonce, {} bytes)",
            self.nonce.len(),
            self.ciphertext.len()
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostProfile {
    /// The most connections that still raised throughput.
    pub connections: u16,
    pub updated_at: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueRecord {
    pub id: QueueId,
    pub name: String,
    pub max_active: u16,
    pub directory: Option<PathBuf>,
    pub is_paused: bool,
    pub position: i64,
    pub download_limit: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskFull {
    pub volume: Option<Label>,
    pub needed_bytes: Option<u64>,
    pub is_data_folder: bool,
}

impl DiskFull {
    pub fn on(volume: Label, needed_bytes: Option<u64>) -> Self {
        Self {
            volume: Some(volume),
            needed_bytes,
            is_data_folder: false,
        }
    }

    pub fn data_folder(volume: Option<Label>) -> Self {
        Self {
            volume,
            needed_bytes: None,
            is_data_folder: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRecord {
    pub id: JobId,
    pub queue: QueueId,
    pub source: JobSource,
    pub status: JobStatus,
    pub scheduling: JobScheduling,
    pub retention: JobRetention,
    pub errors: JobErrors,
    pub content: JobContent,
    pub placement: JobPlacement,
    pub limits: JobLimits,
    pub torrent: JobTorrent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobSource {
    pub input: Locator,
    pub name: String,
    /// Its sealed row opens only under this revision.
    pub context_revision: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobStatus {
    pub state: State,
    pub created_at: Timestamp,
    pub started_at: Option<Timestamp>,
    /// By the wall clock, as shown to people.
    pub completed_at: Option<Timestamp>,
    pub elapsed_seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobScheduling {
    pub retry_at: Option<Timestamp>,
    /// Order among jobs; within a queue, lower starts first.
    pub position: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRetention {
    /// Only moves forward, whatever the clock reads.
    pub completion: Option<u64>,
    /// By the time the engine trusts; `None` while it trusts none.
    pub ages_from: Option<Timestamp>,
    /// Read only to rebuild a lost `history.highest`.
    pub ageing_at: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobErrors {
    pub failure: Option<RecordedFailure>,
    pub disk_full: Option<DiskFull>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobContent {
    pub total_bytes: Option<u64>,
    pub completed_bytes: u64,
    pub mime: Option<Label>,
    pub has_ranges: Option<bool>,
    pub checksums: Vec<Checksum>,
    /// One restart is allowed.
    pub mismatch_restarts: u32,
    /// The server's `Content-Digest` was found wrong, so responses are no longer
    /// checked against it.
    pub ignores_content_digest: bool,
    /// So the next attempt asks for pieces from its first request.
    pub has_seen_content_digest: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobPlacement {
    /// `None` means `storage.default_dir`.
    pub directory: Option<PathBuf>,
    pub category: String,
    /// The person chose it, so the job's name and type no longer change it.
    pub is_category_chosen: bool,
    /// Follows the category until the file is first named.
    pub is_folder_by_category: bool,
    /// Category sorting left the job in its folder, as its category's would be too long.
    pub folder_kept: Option<FolderKept>,
    /// Removing it with its data, Open, and Reveal leave the file alone.
    pub is_file_replaced: bool,
    /// No later write changes it, and its row is deleted as it completes.
    pub is_private_download: bool,
    pub conflict: JobConflict,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobLimits {
    pub max_connections: Option<u16>,
    pub download_limit: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobTorrent {
    /// Seeding is not a state.
    pub seeding: Option<Seeding>,
    pub swarm: SwarmOptions,
}

/// Kept, cleared and replaced as one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedFailure {
    pub message: Message,
    pub detail: Option<FailureDetail>,
    pub challenge: Option<AuthChallenge>,
    pub retry_kind: Option<JobErrorKind>,
    /// The final HTTP response's status, when the failure came from one
    /// (`from_status`, or a proxy's HTTP answer); absent for network, TLS,
    /// disk and other non-HTTP failures.
    pub http_status: Option<u16>,
}

impl RecordedFailure {
    pub fn said(message: Message) -> Self {
        Self {
            message,
            detail: None,
            challenge: None,
            retry_kind: None,
            http_status: None,
        }
    }

    pub fn of(failure: AdapterFailure) -> Self {
        Self {
            message: Message::cut(failure.message),
            detail: failure.detail,
            challenge: failure.challenge.map(|challenge| *challenge),
            retry_kind: None,
            http_status: failure.status,
        }
    }

    pub fn waited_after(failure: &AdapterFailure) -> Self {
        Self {
            message: Message::cut(failure.message.clone()),
            detail: failure.detail,
            challenge: failure.challenge.as_deref().cloned(),
            retry_kind: Some(failure.kind),
            http_status: failure.status,
        }
    }
}

impl JobRecord {
    pub fn failure_message(&self) -> Option<&Message> {
        self.errors.failure.as_ref().map(|failure| &failure.message)
    }

    pub fn failure_detail(&self) -> Option<FailureDetail> {
        self.errors.failure.as_ref().and_then(|failure| failure.detail)
    }

    pub fn retry_kind(&self) -> Option<JobErrorKind> {
        self.errors
            .failure
            .as_ref()
            .and_then(|failure| failure.retry_kind)
    }

    pub fn failure_http_status(&self) -> Option<u16> {
        self.errors
            .failure
            .as_ref()
            .and_then(|failure| failure.http_status)
    }

    pub fn failure_challenge(&self) -> Option<&AuthChallenge> {
        self.errors
            .failure
            .as_ref()
            .and_then(|failure| failure.challenge.as_ref())
    }

    pub fn cut_texts(&self) -> CutTexts {
        let mut cut = CutTexts::default();
        let challenge = self.failure_challenge();
        cut.note(
            JobText::ErrorMessage,
            self.failure_message().is_some_and(Bounded::is_cut),
        );
        cut.note(
            JobText::Mime,
            self.content.mime.as_ref().is_some_and(Bounded::is_cut),
        );
        let volume = self
            .errors
            .disk_full
            .as_ref()
            .and_then(|full| full.volume.as_ref())
            .is_some_and(Bounded::is_cut);
        cut.note(JobText::DiskFullVolume, volume);
        cut.note(
            JobText::Origin,
            challenge.is_some_and(|asked| asked.origin.is_cut()),
        );
        cut
    }

    /// Stored texts are within bounds but may have been cut to them.
    pub fn mark_cut(&mut self, cut: &CutTexts) {
        if let Some(failure) = &mut self.errors.failure {
            failure.message.mark(cut.contains(JobText::ErrorMessage));
            if let Some(challenge) = &mut failure.challenge {
                challenge.origin.mark(cut.contains(JobText::Origin));
            }
        }
        if let Some(mime) = &mut self.content.mime {
            mime.mark(cut.contains(JobText::Mime));
        }
        if let Some(volume) = self
            .errors
            .disk_full
            .as_mut()
            .and_then(|full| full.volume.as_mut())
        {
            volume.mark(cut.contains(JobText::DiskFullVolume));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryCut {
    AgedBefore(Timestamp),
    BeyondNewest(u32),
    Unaged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ageing {
    pub at: Timestamp,
    pub through: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub job: JobId,
    pub completion: u64,
    pub ages_from: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceRecord {
    pub id: ResourceId,
    pub job: JobId,
    pub name: String,
    pub size: Option<u64>,
    pub validator: Option<Validator>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobBelongings {
    pub job: JobId,
    pub resources: Vec<ResourceRecord>,
    pub segment_maps: Vec<(ResourceId, Vec<u8>)>,
    pub request_context: Option<SealedContext>,
    pub last_response: Option<ProbeResponse>,
    pub torrent: Option<TorrentRecord>,
    pub torrent_progress: Option<TorrentProgress>,
    pub log: Vec<LoggedEntry>,
}
