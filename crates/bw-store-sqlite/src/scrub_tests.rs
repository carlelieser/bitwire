//! The copy written before a migration, taken while a private download is
//! still unfinished: it holds none of it, it keeps every other job, and a
//! crash or a failure leaves no unscrubbed copy behind (ARCHITECTURE §8.1).

use std::path::Path;

use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::log::{LogEntry, LogEvent};
use bw_core::ports::{
    JobRecord, QueueRecord, SealedContext, StateError, StateErrorKind, StatePort, StateWrite,
};
use bw_core::time::Timestamp;
use rusqlite::Connection;

use super::super::scrub;
use crate::{SqliteStore, latest_schema, migrate};

const PRIVATE: JobId = JobId::from_parts(1, 1);
const PUBLIC: JobId = JobId::from_parts(2, 2);
/// One word each, as the search index holds the words of a name and link,
/// each starting with a letter of its own: the index stores a word after
/// the shared start of the word before it, which would hide it from a scan.
const SENTINELS: [&str; 4] = ["lemurname", "marmothost", "ocelotpath", "pumasealed"];

/// The private job holds the sentinels; the ordinary one holds none.
fn job(id: JobId, is_private: bool) -> JobRecord {
    let (name, link) = if is_private {
        ("lemurname.iso", "https://marmothost.example/ocelotpath")
    } else {
        ("kept.iso", "https://example.com/kept.iso")
    };
    JobRecord {
        name: name.to_owned(),
        created_at: Timestamp(1),
        category: bw_core::category::OTHER.to_owned(),
        is_private_download: is_private,
        ..JobRecord::queued(id, QueueId::from_parts(1, 1), Locator::parse(link).expect("link"))
    }
}

/// A database at the newest schema holding an unfinished private job with
/// a request context and a log entry, and an ordinary job.
async fn stored(path: &Path) {
    let store = SqliteStore::open(path).expect("open");
    let queue = QueueRecord {
        id: QueueId::from_parts(1, 1),
        name: "Main".into(),
        max_active: 3,
        directory: None,
        is_paused: false,
        download_limit: None,
        position: 0,
    };
    let (private, public) = (job(PRIVATE, true), job(PUBLIC, false));
    let sealed = SealedContext {
        nonce: vec![7; 24],
        ciphertext: b"pumasealed".to_vec(),
    };
    let entry = LogEntry {
        at: Timestamp(1),
        event: LogEvent::Started,
    };
    let writes = vec![
        StateWrite::PutQueue(queue),
        StateWrite::put_job(private),
        StateWrite::put_job(public),
        StateWrite::PutRequestContext { job: PRIVATE, sealed },
        StateWrite::AppendLog { job: PRIVATE, entry },
    ];
    store.commit(writes).await.expect("commit");
}

/// The names in `dir` that start with `bitwire.db.<kind>-`, and whether
/// any of those files holds a sentinel.
fn scanned(dir: &Path, kind: &str) -> (Vec<String>, bool) {
    let prefix = format!("bitwire.db.{kind}-");
    let mut names = Vec::new();
    let mut is_held = false;
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let path = entry.expect("entry").path();
        let name = path.file_name().expect("name").to_string_lossy().into_owned();
        if !name.starts_with(&prefix) {
            continue;
        }
        let bytes = std::fs::read(&path).expect("read");
        let holds = |word: &str| bytes.windows(word.len()).any(|window| window == word.as_bytes());
        is_held |= SENTINELS.iter().any(|word| holds(word));
        names.push(name);
    }
    names.sort();
    (names, is_held)
}

fn backup_name() -> String {
    format!("bitwire.db.pre-{}", latest_schema())
}

#[tokio::test]
async fn the_backup_holds_no_private_job_and_keeps_every_other() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("bitwire.db");
    stored(&path).await;
    let connection = Connection::open(&path).expect("open");

    migrate::back_up(&connection, &path, latest_schema()).expect("back up");

    let (names, is_held) = scanned(dir.path(), "pre");
    assert_eq!(names, [backup_name()], "only the backup, with no side file");
    assert!(!is_held, "the backup holds a private job");
    assert!(scanned(dir.path(), "scrub").0.is_empty());
    let copy = Connection::open(dir.path().join(backup_name())).expect("open the copy");
    let ids: Vec<String> = copy
        .prepare("SELECT id FROM jobs")
        .expect("prepare")
        .query_map([], |row| row.get(0))
        .expect("query")
        .collect::<rusqlite::Result<_>>()
        .expect("rows");
    assert_eq!(ids, [PUBLIC.to_string()]);
}

#[tokio::test]
async fn a_copy_a_crash_left_unscrubbed_is_deleted_at_the_next_open() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("bitwire.db");
    stored(&path).await;
    let connection = Connection::open(&path).expect("open");
    let copy = scrub::copy_path(&path, latest_schema());
    scrub::write_copy(&connection, &copy).expect("copy");
    drop(connection);
    assert!(
        scanned(dir.path(), "scrub").1,
        "the crash left the private job behind"
    );

    let store = SqliteStore::open(&path).expect("open");

    assert!(
        scanned(dir.path(), "scrub").0.is_empty(),
        "the copy is still on disk"
    );
    assert!(!scanned(dir.path(), "pre").1);
    drop(store);
}

#[tokio::test]
async fn a_copy_that_cannot_be_scrubbed_is_deleted_and_refuses_the_migration() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("bitwire.db");
    stored(&path).await;
    let connection = Connection::open(&path).expect("open");
    let refuse =
        "CREATE TRIGGER refuse_deletes BEFORE DELETE ON jobs BEGIN SELECT RAISE(ABORT, 'refused'); END;";
    connection.execute_batch(refuse).expect("trigger");

    let refused = migrate::back_up(&connection, &path, latest_schema());

    assert!(refused.is_err(), "the migration went on");
    assert!(
        scanned(dir.path(), "scrub").0.is_empty(),
        "the copy is still on disk"
    );
    assert!(
        scanned(dir.path(), "pre").0.is_empty(),
        "an unscrubbed backup was kept"
    );
}

#[test]
fn a_missing_copy_fails_its_scrub_and_is_not_created() {
    let dir = tempfile::tempdir().expect("dir");
    let copy = scrub::copy_path(&dir.path().join("bitwire.db"), latest_schema());

    let scrubbed = scrub::scrub(&copy);

    assert!(scrubbed.is_err(), "an absent copy was scrubbed");
    assert!(!copy.exists(), "the scrub made the copy");
}

/// A database whose second table's first page is overwritten, so a copy
/// reads the first table and fails part way on the second.
fn damaged_part_way(path: &Path) -> Connection {
    let connection = Connection::open(path).expect("open");
    connection
        .execute_batch(
            "CREATE TABLE first (x BLOB); INSERT INTO first VALUES (zeroblob(100000));
             CREATE TABLE second (x BLOB); INSERT INTO second VALUES (zeroblob(100000));",
        )
        .expect("fill");
    let query =
        "SELECT rootpage, (SELECT page_size FROM pragma_page_size) FROM sqlite_schema WHERE name = 'second'";
    let (page, size): (i64, i64) = connection
        .query_row(query, [], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("page");
    drop(connection);
    let mut bytes = std::fs::read(path).expect("read");
    let start = usize::try_from((page - 1) * size).expect("offset");
    let end = start + usize::try_from(size).expect("size");
    bytes[start..end].fill(0xff);
    std::fs::write(path, bytes).expect("damage");
    Connection::open(path).expect("reopen")
}

#[test]
fn a_copy_that_fails_part_way_leaves_no_partial_file() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("bitwire.db");
    let connection = damaged_part_way(&path);
    let copy = scrub::copy_path(&path, latest_schema());

    let written = scrub::write_copy(&connection, &copy);

    assert!(written.is_err(), "a damaged database was copied");
    assert!(!copy.exists(), "the partial copy was kept");
}

#[test]
fn a_partial_copy_that_cannot_be_deleted_is_named_after_the_copys_failure() {
    let failed = StateError::new(StateErrorKind::Corrupt, "the copy failed");
    let removed = Err(StateError::new(StateErrorKind::Io, "could not delete it"));

    let joined = scrub::joined(failed, removed);

    assert_eq!(joined.kind, StateErrorKind::Corrupt, "the first failure's kind");
    assert_eq!(joined.message, "the copy failed; could not delete it");
}
