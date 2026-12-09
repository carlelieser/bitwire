use super::{JobErrorKind, PauseReason, StepIndex};

/// Something that happened to a job: an engine observation or a client command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// The scheduler granted the job a queue slot.
    SlotGranted,
    /// The input needs a resolver: no adapter handles it directly, or the
    /// probe reported a MIME type a resolver accepts.
    ResolverNeeded,
    Resolved,
    ProbeSucceeded,
    /// A transient error left no source able to progress, or the network is down.
    Stalled,
    /// The backoff elapsed or connectivity returned.
    WaitEnded,
    /// Every byte of every selected resource is on disk.
    BytesComplete,
    /// Digests match, or none are known, and the file is finalized.
    Verified,
    /// A digest did not match. The first mismatch restarts the download once.
    DigestMismatch {
        has_restarted: bool,
    },
    /// The current post-processing step succeeded and `next` follows it.
    StepSucceeded {
        next: StepIndex,
    },
    /// The last post-processing step succeeded, or none are configured.
    StepsSucceeded,
    StepFailed {
        step: StepIndex,
        kind: JobErrorKind,
    },
    /// A fatal error, or retries exhausted.
    Fatal(JobErrorKind),
    Pause(PauseReason),
    Resume(ResumeScope),
    /// `job.retry`.
    Retry,
    /// `job.refreshSource`.
    RefreshSource,
}

impl Event {
    /// Events that cut short whatever the job is doing.
    pub(crate) fn is_interruption(self) -> bool {
        matches!(self, Self::Stalled | Self::Fatal(_) | Self::Pause(_))
    }
}

/// Which paused jobs a resume command applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResumeScope {
    /// `job.resume`: any pause reason.
    Job,
    /// `engine.resumeAll`: only jobs paused by `engine.pauseAll`.
    All,
    /// `queue.resume`: only jobs paused by `queue.pause`.
    Queue,
    /// `job.answer`: only jobs waiting for input.
    Answer,
}

impl ResumeScope {
    pub(crate) fn covers(self, reason: PauseReason) -> bool {
        match self {
            Self::Job => true,
            Self::All => reason == PauseReason::All,
            Self::Queue => reason == PauseReason::Queue,
            Self::Answer => reason == PauseReason::InputRequired,
        }
    }
}
