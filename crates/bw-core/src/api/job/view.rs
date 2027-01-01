use super::{ChecksumView, DiskFullView, JobErrorView, JobView, PausedReason};
use crate::bounded::Bounded;
use crate::checksum::Algorithm;
use crate::job::{Failure, JobErrorKind, State};
use crate::ports::{DiskFull, JobRecord};
use crate::text_bounds::{CutTexts, JobText, cut};

#[derive(Default)]
struct Shown {
    cut: CutTexts,
}

impl Shown {
    /// Cut, since a job stored before the bounds may hold a longer text.
    fn text(&mut self, text: JobText, value: &str) -> String {
        let (kept, is_cut) = cut(text, value);
        self.cut.note(text, is_cut);
        kept.to_owned()
    }

    fn given<const MAX: usize>(&mut self, text: JobText, value: &Bounded<MAX>) -> String {
        self.cut.note(text, value.is_cut());
        value.as_str().to_owned()
    }
}

/// The texts cut for showing, with the marks the cutting left.
struct Texts {
    input: String,
    directory: Option<String>,
    mime: Option<String>,
    disk_full: Option<DiskFullView>,
    paused_reason: Option<PausedReason>,
    error: Option<JobErrorView>,
    last_error: Option<JobErrorView>,
    shown: Shown,
}

impl Texts {
    fn of(job: &JobRecord) -> Self {
        let mut shown = Shown::default();
        let (paused_reason, error) = reason(job, &mut shown);
        Self {
            last_error: JobErrorView::retried_shown(job, &mut shown),
            input: shown.text(JobText::Input, &job.source.input.to_string()),
            directory: job
                .placement
                .directory
                .as_ref()
                .map(|folder| shown.text(JobText::Directory, &folder.display().to_string())),
            mime: job
                .content
                .mime
                .as_ref()
                .map(|mime| shown.given(JobText::Mime, mime)),
            disk_full: job
                .errors
                .disk_full
                .as_ref()
                .map(|full| DiskFullView::new(full, &mut shown)),
            paused_reason,
            error,
            shown,
        }
    }
}

impl JobErrorView {
    pub fn of(job: &JobRecord) -> Option<Self> {
        Self::shown(job, &mut Shown::default())
    }

    pub fn retried(job: &JobRecord) -> Option<Self> {
        Self::retried_shown(job, &mut Shown::default())
    }

    /// Only a wait after a failed attempt has a `retry_at`.
    fn retried_shown(job: &JobRecord, shown: &mut Shown) -> Option<Self> {
        let is_retry_wait = job.status.state == State::Waiting && job.scheduling.retry_at.is_some();
        let kind = job.retry_kind().filter(|_| is_retry_wait)?;
        Some(Self::recorded(kind, job, shown))
    }

    fn shown(job: &JobRecord, shown: &mut Shown) -> Option<Self> {
        let State::Failed(Failure { kind, .. }) = job.status.state else {
            return None;
        };
        Some(Self::recorded(kind, job, shown))
    }

    fn recorded(kind: JobErrorKind, job: &JobRecord, shown: &mut Shown) -> Self {
        Self {
            kind: kind.name().to_owned(),
            message: job
                .failure_message()
                .map(|message| shown.given(JobText::ErrorMessage, message)),
            detail: job.failure_detail(),
            http_status: job.failure_http_status(),
            challenge: job.failure_challenge().cloned().inspect(|challenge| {
                shown.given(JobText::Origin, &challenge.origin);
            }),
        }
    }
}

fn reason(job: &JobRecord, shown: &mut Shown) -> (Option<PausedReason>, Option<JobErrorView>) {
    match job.status.state {
        State::Paused { reason, .. } => (Some(reason), None),
        _ => (None, JobErrorView::shown(job, shown)),
    }
}

impl DiskFullView {
    fn new(full: &DiskFull, shown: &mut Shown) -> Self {
        Self {
            volume: full
                .volume
                .as_ref()
                .map(|volume| shown.given(JobText::DiskFullVolume, volume)),
            needed_bytes: full.needed_bytes,
            data_folder: full.is_data_folder,
        }
    }
}

fn checksum_views(job: &JobRecord, is_supported: impl Fn(&Algorithm) -> bool) -> Vec<ChecksumView> {
    job.content
        .checksums
        .iter()
        .map(|checksum| ChecksumView::new(checksum, &is_supported, job.content.ignores_content_digest))
        .collect()
}

impl JobView {
    pub fn new(job: &JobRecord, is_supported: impl Fn(&Algorithm) -> bool) -> Self {
        let texts = Texts::of(job);
        Self {
            id: job.id.to_string(),
            queue: job.queue.to_string(),
            name: job.source.name.clone(),
            input: texts.input,
            state: job.status.state.into(),
            paused_reason: texts.paused_reason,
            disk_full: texts.disk_full,
            error: texts.error,
            last_error: texts.last_error,
            directory: texts.directory,
            category: job.placement.category.clone(),
            is_category_chosen: job.placement.is_category_chosen,
            folder_kept: job.placement.folder_kept.clone(),
            total_bytes: job.content.total_bytes,
            completed_bytes: job.content.completed_bytes,
            mime: texts.mime,
            has_ranges: job.content.has_ranges,
            created_at: job.status.created_at.0,
            completed_at: job.status.completed_at.map(|at| at.0),
            started_at: job.status.started_at.map(|at| at.0),
            retry_at: retry_at(job),
            elapsed_seconds: job.status.elapsed_seconds,
            position: job.scheduling.position,
            checksums: checksum_views(job, is_supported),
            max_connections: job.limits.max_connections,
            download_limit: job.limits.download_limit,
            conflict: job.placement.conflict.policy,
            file_replaced: job.placement.is_file_replaced,
            is_private: job.placement.is_private_download,
            segments: None,
            connections: None,
            request: None,
            target_connections: None,
            host_connection_limit: None,
            log: None,
            id_prefix_length: None,
            cut: texts.shown.cut,
        }
    }
}

fn retry_at(job: &JobRecord) -> Option<i64> {
    job.scheduling
        .retry_at
        .filter(|_| job.status.state == State::Waiting)
        .map(|at| at.0)
}
