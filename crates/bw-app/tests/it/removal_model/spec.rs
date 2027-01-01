//! What the spec says a removal and a restore do, written apart from the
//! engine.

use std::path::PathBuf;

use bw_app::{Data, Group};
use bw_core::job::State;
use bw_core::ports::JobRecord;
use bw_core::ports::{JobScheduling, JobStatus};

use crate::support::folder;

pub fn admits(expect: Option<Group>, state: State) -> bool {
    let is_finished = state == State::Complete;
    match expect {
        None => true,
        Some(Group::Finished) => is_finished,
        Some(Group::Unfinished) => !is_finished,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    Nothing,
    Trash(PathBuf),
    DeletePart(PathBuf),
    Final,
}

impl Work {
    pub fn is_real(&self) -> bool {
        matches!(self, Self::Trash(_) | Self::DeletePart(_))
    }
}

pub fn path_in(record: &JobRecord, name: &str) -> PathBuf {
    record.placement.directory.clone().unwrap_or_else(folder).join(name)
}

pub fn work(record: &JobRecord, part: Option<&str>, data: Data) -> Work {
    if record.status.state == State::Complete {
        let is_own_file = !record.placement.is_file_replaced;
        return match data {
            Data::Delete if is_own_file => Work::Trash(path_in(record, &record.source.name)),
            _ => Work::Nothing,
        };
    }
    match (data, part) {
        (Data::Keep, _) => Work::Nothing,
        (_, Some(part)) => Work::DeletePart(path_in(record, part)),
        (_, None) => Work::Final,
    }
}

pub fn returning(record: &JobRecord) -> JobRecord {
    if !holds_slot(record.status.state) {
        return record.clone();
    }
    JobRecord {
        status: JobStatus {
            state: State::Queued,
            started_at: None,
            ..record.clone().status
        },
        scheduling: JobScheduling {
            retry_at: None,
            ..record.clone().scheduling
        },
        ..record.clone()
    }
}

pub fn holds_slot(state: State) -> bool {
    matches!(
        state,
        State::Starting
            | State::Resolving
            | State::Active
            | State::Waiting
            | State::Verifying
            | State::PostProcessing { .. }
    )
}

pub fn fold(path: &std::path::Path, is_case_insensitive: bool) -> String {
    let text = path.to_string_lossy();
    if is_case_insensitive {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}
