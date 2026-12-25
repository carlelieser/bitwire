//! The records the state store keeps (ARCHITECTURE §5, §8.1).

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

/// A job's request context as it is stored: XChaCha20-Poly1305 ciphertext
/// and its nonce (ARCHITECTURE §5). `Debug` shows only the lengths.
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

/// What the engine learned about one `scheme://host:port` (ARCHITECTURE §5).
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
    /// Folder for jobs added to the queue without one of their own.
    pub directory: Option<PathBuf>,
    /// `queue.pause`: none of its jobs start until `queue.resume`.
    pub is_paused: bool,
    /// Order among queues; lower is listed first.
    pub position: i64,
    /// Bytes per second its jobs download at most together; `None` is
    /// unlimited (F-2.4).
    pub download_limit: Option<u64>,
}

/// The volume a job found full and how much more room it needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskFull {
    /// `None` only for the data folder's volume when it cannot be read.
    pub volume: Option<Label>,
    /// `None` when the job's size is unknown, or the volume had room again
    /// by the time it was measured; always `None` for the data folder.
    pub needed_bytes: Option<u64>,
    /// The store's disk, not the download's.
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
    pub name: String,
    pub input: Locator,
    pub state: State,
    /// The failure the job is in, or the one it waits to retry; `None` with
    /// neither, or when the failure came without a message.
    pub failure: Option<RecordedFailure>,
    /// The revision of the job's sealed request context; its row opens
    /// only under this one.
    pub context_revision: u32,
    /// What a `disk_full` pause ran into; `None` in any other state, or
    /// when the volume could not be read.
    pub disk_full: Option<DiskFull>,
    /// The folder the job's files go to; `None` means `storage.default_dir`.
    pub directory: Option<PathBuf>,
    pub total_bytes: Option<u64>,
    pub completed_bytes: u64,
    /// The media type the last probe reported.
    pub mime: Option<Label>,
    /// Whether the last probe found range support, so the download can
    /// resume; `None` until the job has been probed.
    pub has_ranges: Option<bool>,
    pub created_at: Timestamp,
    /// When the job last completed, by the wall clock, as shown to people.
    pub completed_at: Option<Timestamp>,
    /// The job's place in the order jobs completed in, which only moves
    /// forward whatever the clock reads; `None` until it first completes.
    pub completion: Option<u64>,
    /// When the job started to age in the history, by the time the engine
    /// trusts (FEATURES F-3.4); `None` while the engine trusts none yet.
    pub ages_from: Option<Timestamp>,
    /// The believed time its ageing started, before its own completion
    /// time was applied to `ages_from`; written with it, and read only to
    /// rebuild a lost `history.highest`.
    pub ageing_at: Option<Timestamp>,
    /// When the run in progress began; `None` while the job holds no queue slot.
    pub started_at: Option<Timestamp>,
    /// When the next attempt starts; `Some` only while the job is `Waiting`.
    pub retry_at: Option<Timestamp>,
    /// Seconds spent holding a queue slot in runs that have ended.
    pub elapsed_seconds: u64,
    /// Order among jobs; within a queue, lower starts first.
    pub position: i64,
    /// The digests the file must match, from the user, the server, or a
    /// sidecar file, with what the last verification found (F-4.1).
    pub checksums: Vec<Checksum>,
    /// Downloads started over after a checksum mismatch since the job was
    /// added or last re-downloaded; one is allowed (ARCHITECTURE §7.6).
    pub mismatch_restarts: u32,
    /// The job's own `connections.per_job`; `None` uses the setting.
    pub max_connections: Option<u16>,
    /// The job's own download limit in bytes per second, under its
    /// queue's and the engine's; `None` has none.
    pub download_limit: Option<u64>,
    /// The server's `Content-Digest` was found wrong, so the job no longer
    /// checks responses against it, until it is re-downloaded.
    pub ignores_content_digest: bool,
    /// A response gave a `Content-Digest` worth checking, so the next
    /// attempt asks for pieces from its first request.
    pub has_seen_content_digest: bool,
    /// The id of its category (F-3.3).
    pub category: String,
    /// The person set the category, so the job's name and type no longer change it.
    pub is_category_chosen: bool,
    /// The folder is its category's and follows the category until the
    /// file is first named.
    pub is_folder_by_category: bool,
    /// Category sorting left the job in its folder, as its category's
    /// would be too long; until sorting places it or its folder is set.
    pub folder_kept: Option<FolderKept>,
    /// Another job's download replaced this finished job's file: removing
    /// it with its data, Open, and Reveal leave the file alone.
    pub is_file_replaced: bool,
    /// A private download (FEATURES F-7.3), chosen when it was added: no
    /// later write changes it, and its row is deleted as it completes.
    pub is_private_download: bool,
    /// What the job does when a file has its name, fixed when it was added.
    pub conflict: JobConflict,
    /// Where a complete torrent job is with seeding; `None` for any other
    /// job. Seeding is not a state (ARCHITECTURE §5.1).
    pub seeding: Option<Seeding>,
    /// A torrent job's own options; the defaults for any other job.
    pub swarm: SwarmOptions,
}

/// A job's last failure, kept, cleared and replaced as one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedFailure {
    pub message: Message,
    pub detail: Option<FailureDetail>,
    pub challenge: Option<AuthChallenge>,
    /// `None` for a failure the job is in, whose kind is in its state.
    pub retry_kind: Option<JobErrorKind>,
}

impl RecordedFailure {
    pub fn said(message: Message) -> Self {
        Self {
            message,
            detail: None,
            challenge: None,
            retry_kind: None,
        }
    }

    pub fn of(failure: AdapterFailure) -> Self {
        Self {
            message: Message::cut(failure.message),
            detail: failure.detail,
            challenge: failure.challenge.map(|challenge| *challenge),
            retry_kind: None,
        }
    }

    pub fn waited_after(failure: &AdapterFailure) -> Self {
        Self {
            message: Message::cut(failure.message.clone()),
            detail: failure.detail,
            challenge: failure.challenge.as_deref().cloned(),
            retry_kind: Some(failure.kind),
        }
    }
}

impl JobRecord {
    pub fn failure_message(&self) -> Option<&Message> {
        self.failure.as_ref().map(|failure| &failure.message)
    }

    pub fn failure_detail(&self) -> Option<FailureDetail> {
        self.failure.as_ref().and_then(|failure| failure.detail)
    }

    pub fn retry_kind(&self) -> Option<JobErrorKind> {
        self.failure.as_ref().and_then(|failure| failure.retry_kind)
    }

    pub fn failure_challenge(&self) -> Option<&AuthChallenge> {
        self.failure
            .as_ref()
            .and_then(|failure| failure.challenge.as_ref())
    }

    /// Which texts a server or the system gave were cut as they were
    /// stored: what a store keeps with the job's options, beside the texts.
    pub fn cut_texts(&self) -> CutTexts {
        let mut cut = CutTexts::default();
        let challenge = self.failure_challenge();
        cut.note(
            JobText::ErrorMessage,
            self.failure_message().is_some_and(Bounded::is_cut),
        );
        cut.note(JobText::Mime, self.mime.as_ref().is_some_and(Bounded::is_cut));
        let volume = self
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

    /// Marks the texts `cut` names as cut: a stored job read back, whose
    /// texts are within their bounds but may have been cut to them.
    pub fn mark_cut(&mut self, cut: &CutTexts) {
        if let Some(failure) = &mut self.failure {
            failure.message.mark(cut.contains(JobText::ErrorMessage));
            if let Some(challenge) = &mut failure.challenge {
                challenge.origin.mark(cut.contains(JobText::Origin));
            }
        }
        if let Some(mime) = &mut self.mime {
            mime.mark(cut.contains(JobText::Mime));
        }
        if let Some(volume) = self.disk_full.as_mut().and_then(|full| full.volume.as_mut()) {
            volume.mark(cut.contains(JobText::DiskFullVolume));
        }
    }
}

/// Which `Complete` jobs with a place in the completion order the
/// retention pass reads (FEATURES F-3.4), oldest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryCut {
    /// Those that started to age before this time, by that time, then id.
    AgedBefore(Timestamp),
    /// Those beyond the newest this many, by the completion order.
    BeyondNewest(u32),
    /// Those that have not started to age, by id.
    Unaged,
}

/// Which complete jobs not yet ageing start to age, and when (FEATURES
/// F-3.4): those placed no later than `through` in the completion order,
/// each at `at` or its own completion time where that is later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ageing {
    pub at: Timestamp,
    pub through: u64,
}

/// What the retention pass reads of a complete job.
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
    /// What a resumed range must still match (ARCHITECTURE §7.3).
    pub validator: Option<Validator>,
}

/// What the store keeps of a job beside its row, as a removal takes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobBelongings {
    pub job: JobId,
    pub resources: Vec<ResourceRecord>,
    /// The serialized segment map of each resource that has one.
    pub segment_maps: Vec<(ResourceId, Vec<u8>)>,
    pub request_context: Option<SealedContext>,
    pub last_response: Option<ProbeResponse>,
    /// A torrent job's torrent, with its priorities.
    pub torrent: Option<TorrentRecord>,
    /// What a torrent job has done.
    pub torrent_progress: Option<TorrentProgress>,
    /// Its log, oldest first.
    pub log: Vec<LoggedEntry>,
}
