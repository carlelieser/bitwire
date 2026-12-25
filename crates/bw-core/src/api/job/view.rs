//! How a job's record becomes the view clients see: each text within its
//! bound, and the cut ones named.

use super::{ChecksumView, DiskFullView, JobErrorView, JobView, PausedReason};
use crate::bounded::Bounded;
use crate::checksum::Algorithm;
use crate::job::{Failure, JobErrorKind, State};
use crate::ports::{DiskFull, JobRecord};
use crate::text_bounds::{CutTexts, JobText, cut};

/// The texts of one view, each within its bound, and which were cut.
#[derive(Default)]
struct Shown {
    cut: CutTexts,
}

impl Shown {
    /// A text a person or a client gave, cut as it is shown: a job stored
    /// before the bounds may hold one past them.
    fn text(&mut self, text: JobText, value: &str) -> String {
        let (kept, is_cut) = cut(text, value);
        self.cut.note(text, is_cut);
        kept.to_owned()
    }

    /// A text a server or the system gave, within its bound since it was
    /// stored; named when it was cut.
    fn given<const MAX: usize>(&mut self, text: JobText, value: &Bounded<MAX>) -> String {
        self.cut.note(text, value.is_cut());
        value.as_str().to_owned()
    }
}

/// The parts of a view that hold text a job stored or was told.
struct Texts {
    input: String,
    directory: Option<String>,
    mime: Option<String>,
    disk_full: Option<DiskFullView>,
    paused_reason: Option<PausedReason>,
    error: Option<JobErrorView>,
    last_error: Option<JobErrorView>,
}

impl Texts {
    fn of(job: &JobRecord, shown: &mut Shown) -> Self {
        let (paused_reason, error) = reason(job, shown);
        Self {
            last_error: JobErrorView::retried_shown(job, shown),
            input: shown.text(JobText::Input, &job.input.to_string()),
            directory: job
                .directory
                .as_ref()
                .map(|folder| shown.text(JobText::Directory, &folder.display().to_string())),
            mime: job.mime.as_ref().map(|mime| shown.given(JobText::Mime, mime)),
            disk_full: job.disk_full.as_ref().map(|full| DiskFullView::new(full, shown)),
            paused_reason,
            error,
        }
    }
}

impl JobErrorView {
    /// What `job` failed with, its message within its bound; none unless
    /// it is failed.
    pub fn of(job: &JobRecord) -> Option<Self> {
        Self::shown(job, &mut Shown::default())
    }

    /// What `job` waits to retry, its message within its bound; none unless
    /// it waits for a retry after a failure.
    pub fn retried(job: &JobRecord) -> Option<Self> {
        Self::retried_shown(job, &mut Shown::default())
    }

    /// A wait for the network has no `retry_at`, and a failed job's kind is
    /// in its state, so only a wait after a failed attempt shows one.
    fn retried_shown(job: &JobRecord, shown: &mut Shown) -> Option<Self> {
        let is_retry_wait = job.state == State::Waiting && job.retry_at.is_some();
        let kind = job.retry_error_kind.filter(|_| is_retry_wait)?;
        Some(Self::of_columns(kind, job, shown))
    }

    fn shown(job: &JobRecord, shown: &mut Shown) -> Option<Self> {
        let State::Failed(Failure { kind, .. }) = job.state else {
            return None;
        };
        Some(Self::of_columns(kind, job, shown))
    }

    /// The failure `job` keeps beside `kind`: its message, detail, and
    /// challenge.
    fn of_columns(kind: JobErrorKind, job: &JobRecord, shown: &mut Shown) -> Self {
        Self {
            kind: kind.name().to_owned(),
            message: job
                .error_message
                .as_ref()
                .map(|message| shown.given(JobText::ErrorMessage, message)),
            detail: job.error_detail,
            challenge: job.error_challenge.clone().inspect(|challenge| {
                shown.given(JobText::Origin, &challenge.origin);
            }),
        }
    }
}

/// Why a paused job waits, or what a failed one failed with.
fn reason(job: &JobRecord, shown: &mut Shown) -> (Option<PausedReason>, Option<JobErrorView>) {
    match job.state {
        State::Paused { reason, .. } => (Some(reason), None),
        _ => (None, JobErrorView::shown(job, shown)),
    }
}

impl DiskFullView {
    fn new(full: &DiskFull, shown: &mut Shown) -> Self {
        Self {
            volume: shown.given(JobText::DiskFullVolume, &full.volume),
            needed_bytes: full.needed_bytes,
        }
    }
}

/// The job's checksums as clients see them; one whose algorithm
/// `is_supported` refuses shows as unsupported.
fn checksum_views(job: &JobRecord, is_supported: impl Fn(&Algorithm) -> bool) -> Vec<ChecksumView> {
    job.checksums
        .iter()
        .map(|checksum| ChecksumView::new(checksum, &is_supported, job.ignores_content_digest))
        .collect()
}

impl JobView {
    /// The view of `job`; a checksum whose algorithm `is_supported` refuses
    /// shows as unsupported.
    pub fn new(job: &JobRecord, is_supported: impl Fn(&Algorithm) -> bool) -> Self {
        let mut shown = Shown::default();
        let texts = Texts::of(job, &mut shown);
        Self {
            id: job.id.to_string(),
            queue: job.queue.to_string(),
            name: job.name.clone(),
            input: texts.input,
            state: job.state.into(),
            paused_reason: texts.paused_reason,
            disk_full: texts.disk_full,
            error: texts.error,
            last_error: texts.last_error,
            directory: texts.directory,
            category: job.category.clone(),
            is_category_chosen: job.is_category_chosen,
            folder_kept: job.folder_kept.clone(),
            total_bytes: job.total_bytes,
            completed_bytes: job.completed_bytes,
            mime: texts.mime,
            has_ranges: job.has_ranges,
            created_at: job.created_at.0,
            completed_at: job.completed_at.map(|at| at.0),
            started_at: job.started_at.map(|at| at.0),
            retry_at: retry_at(job),
            elapsed_seconds: job.elapsed_seconds,
            position: job.position,
            checksums: checksum_views(job, is_supported),
            max_connections: job.max_connections,
            download_limit: job.download_limit,
            conflict: job.conflict.policy,
            file_replaced: job.is_file_replaced,
            segments: None,
            connections: None,
            request: None,
            target_connections: None,
            host_connection_limit: None,
            log: None,
            id_prefix_length: None,
            cut: shown.cut,
        }
    }
}

/// When the next attempt starts; only while the job waits for it.
fn retry_at(job: &JobRecord) -> Option<i64> {
    job.retry_at
        .filter(|_| job.state == State::Waiting)
        .map(|at| at.0)
}
