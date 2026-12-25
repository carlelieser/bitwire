//! A replaced sign-in is scrubbed from the copy taken before the migration
//! as a moved one is: the copy's row becomes the live sealed row, which
//! names the key it was sealed under, with the live revision, and only
//! then does the mark clear. A restored copy then opens with the current
//! sign-in, not the one it held when it was taken (#622).

use bw_core::ports::StatePort;
use rusqlite::{Connection, OptionalExtension};

use super::backed::{Folders, quiet_wait, reseal};
use super::fixture::{JOB, Opened, backup};

/// A job's nonce and sealed context, whose header names its key id, and
/// its context revision.
type Row = (Vec<u8>, Vec<u8>, u32);

async fn live_row(opened: &Opened) -> Row {
    let sealed = opened.store.request_context(JOB).await.expect("read");
    let sealed = sealed.expect("the live context");
    let job = opened.store.job(JOB).await.expect("read").expect("the job");
    (sealed.nonce, sealed.ciphertext, job.context_revision)
}

fn backup_row(folders: &Folders) -> Option<Row> {
    let copy = Connection::open(backup(folders.data.path())).expect("the backup");
    let sql = "SELECT nonce, ciphertext, context_revision
               FROM request_ctx JOIN jobs ON jobs.id = request_ctx.job_id WHERE job_id = ?1";
    let row = |row: &rusqlite::Row<'_>| Ok((row.get(0)?, row.get(1)?, row.get(2)?));
    copy.query_row(sql, [JOB.to_string()], row)
        .optional()
        .expect("read")
}

/// Replaces the job's sign-in with a new user agent, and lets the scrub
/// that follows run.
async fn replaced_and_scrubbed(opened: &Opened) {
    let mut owed = opened.engine.scrub_owed();
    reseal(opened, 0).await;
    assert_eq!(opened.mark().await.as_deref(), Some("1"));
    let wait = quiet_wait(opened).await;
    opened.clock.advance_to(wait.due);
    owed.changed().await.expect("the engine lives");
}

/// R1.
#[tokio::test]
async fn a_replaced_sign_ins_scrub_puts_the_live_row_with_its_key_id_and_revision_in_the_backup() {
    let (folders, opened) = Folders::opened().await;
    let older = backup_row(&folders).expect("the backup's row");

    replaced_and_scrubbed(&opened).await;

    let live = live_row(&opened).await;
    assert_ne!(live, older, "the update replaced nothing");
    assert_eq!(backup_row(&folders), Some(live));
    assert_eq!(opened.mark().await, None);
    opened.engine.stop().await;
}

/// R3.
#[tokio::test]
async fn a_backup_restored_after_a_replaced_sign_ins_scrub_opens_with_the_current_sign_in() {
    let (folders, opened) = Folders::opened().await;
    replaced_and_scrubbed(&opened).await;
    opened.engine.stop().await;
    drop(opened);
    let restored = tempfile::tempdir().expect("restored");
    let database = restored.path().join("bitwire.db");
    std::fs::copy(backup(folders.data.path()), database).expect("the restore");

    let again = Opened::start(restored.path(), folders.folder.path(), &folders.credentials).await;

    let context = again
        .engine
        .request_context(JOB)
        .await
        .expect("the context opens");
    assert_eq!(context.user_agent.as_deref(), Some("Agent/0"));
    again.engine.stop().await;
}
