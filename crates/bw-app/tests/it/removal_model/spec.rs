//! What the spec says a removal and a restore do, written here apart from
//! the engine (ARCHITECTURE §9.2, FEATURES §5.1): which jobs a removal may
//! take, what it does with each one's data, and how a job comes back.

use std::path::PathBuf;

use bw_app::{Data, Group};
use bw_core::job::State;
use bw_core::ports::JobRecord;

use crate::support::folder;

/// Whether a removal that confirmed `expect` may take a job in `state`.
pub fn admits(expect: Option<Group>, state: State) -> bool {
    let is_finished = state == State::Complete;
    match expect {
        None => true,
        Some(Group::Finished) => is_finished,
        Some(Group::Unfinished) => !is_finished,
    }
}

/// What a removal does with a job's data once the job is off the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// Nothing: the file or the part stays, and Undo can bring the job back.
    Nothing,
    /// The finished file goes to the Trash.
    Trash(PathBuf),
    /// The part is deleted, which makes the removal final.
    DeletePart(PathBuf),
    /// The job never had a part, so its removal is final.
    Final,
}

impl Work {
    /// Whether the work moves or deletes anything.
    pub fn is_real(&self) -> bool {
        matches!(self, Self::Trash(_) | Self::DeletePart(_))
    }
}

/// Where a job named `name` keeps its file, or its part's target.
pub fn path_in(record: &JobRecord, name: &str) -> PathBuf {
    record.directory.clone().unwrap_or_else(folder).join(name)
}

/// The work `data` asks for a job removed as `record`, whose part, when it
/// has a resource, is for `part`.
pub fn work(record: &JobRecord, part: Option<&str>, data: Data) -> Work {
    if record.state == State::Complete {
        let is_own_file = !record.is_file_replaced;
        return match data {
            Data::Delete if is_own_file => Work::Trash(path_in(record, &record.name)),
            _ => Work::Nothing,
        };
    }
    match (data, part) {
        (Data::Keep, _) => Work::Nothing,
        (_, Some(part)) => Work::DeletePart(path_in(record, part)),
        (_, None) => Work::Final,
    }
}

/// The job as Undo brings it back: a run it was in queues again.
pub fn returning(record: &JobRecord) -> JobRecord {
    if !holds_slot(record.state) {
        return record.clone();
    }
    JobRecord {
        state: State::Queued,
        started_at: None,
        retry_at: None,
        ..record.clone()
    }
}

/// Whether a job in `state` holds one of its queue's slots: it is in a run.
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

/// A name as a volume that ignores case, or not, compares it.
pub fn fold(path: &std::path::Path, is_case_insensitive: bool) -> String {
    let text = path.to_string_lossy();
    if is_case_insensitive {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}
