//! Replies of the commands on jobs named by id as an engine from before
//! their counts sent them still decode (ARCHITECTURE §9: fields are only
//! added, and a client reads a missing one as its default).

use bw_core::api::job::JobsResult;
use bw_core::api::remove::{RemoveResult, RestoreResult};
use serde_json::json;

#[test]
fn a_jobs_reply_without_counts_reads_as_none() {
    let reply: JobsResult = serde_json::from_value(json!({ "jobs": [] })).expect("old shape");

    assert_eq!((reply.changed_count, reply.skips.skipped_count), (0, 0));
    assert!(reply.skips.skipped.is_empty() && reply.ids.is_empty());
}

#[test]
fn a_remove_reply_of_an_older_engine_still_decodes() {
    let old = json!({ "removed": ["01J00000000000000000000000"], "undo": "u" });

    let reply: RemoveResult = serde_json::from_value(old).expect("old shape");

    assert!(reply.ids.is_empty(), "an older engine lists them as `removed`");
    assert_eq!((reply.removed_count, reply.trashed_count), (0, 0));
    assert_eq!(reply.undo.as_deref(), Some("u"));
}

#[test]
fn a_restore_reply_with_only_its_lists_still_decodes() {
    let old = json!({ "jobs": [], "filesNotRestored": [] });

    let reply: RestoreResult = serde_json::from_value(old).expect("old shape");

    assert_eq!((reply.restored_count, reply.files_not_restored_count), (0, 0));
    assert!(reply.ids.is_empty());
}
