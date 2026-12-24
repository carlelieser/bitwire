//! The names a job's state goes by in the command line (FEATURES F-5.2):
//! the ones `ls --state` takes, which the `STATE` column prints.

use bw_core::job::JobState;
use clap::ValueEnum;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum StateName {
    Downloading,
    Queued,
    Waiting,
    Paused,
    Completed,
    Failed,
}

impl StateName {
    /// The wire states that go by this name.
    pub fn wire(self) -> &'static [&'static str] {
        match self {
            Self::Downloading => &["starting", "resolving", "active", "verifying", "post_processing"],
            Self::Queued => &["queued"],
            Self::Waiting => &["waiting"],
            Self::Paused => &["paused"],
            Self::Completed => &["complete"],
            Self::Failed => &["failed"],
        }
    }

    /// The states of a job that is not over.
    pub const NOT_OVER: [Self; 4] = [Self::Downloading, Self::Queued, Self::Waiting, Self::Paused];

    pub fn of(state: JobState) -> Self {
        match state {
            JobState::Queued => Self::Queued,
            JobState::Waiting => Self::Waiting,
            JobState::Paused => Self::Paused,
            JobState::Complete => Self::Completed,
            JobState::Failed => Self::Failed,
            JobState::Starting
            | JobState::Resolving
            | JobState::Active
            | JobState::Verifying
            | JobState::PostProcessing => Self::Downloading,
        }
    }

    pub fn text(self) -> String {
        self.to_possible_value()
            .map(|value| value.get_name().to_owned())
            .expect("every state has a name")
    }
}
