//! Committed fixture databases, one per schema version (issue #331).
//! Regenerate with `cargo run -p bw-store-sqlite --example gen-fixtures`.

use bw_store_sqlite::{SqliteStore, current_schema, latest_schema, restore_backup};
use rusqlite::Connection;

fn fixture_path(version: u32) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("schema-v{version}.db"))
}

fn copy_fixture(version: u32, dir: &std::path::Path) -> std::path::PathBuf {
    let target = dir.join("bitwire.db");
    std::fs::copy(fixture_path(version), &target)
        .unwrap_or_else(|error| panic!("missing fixture schema-v{version}.db: {error}"));
    target
}

fn assert_sentinel_survives(path: &std::path::Path) {
    let connection = Connection::open(path).expect("raw open after migration");
    let queue: String = connection
        .query_row("SELECT name FROM queues WHERE id = 'fixture-queue'", [], |row| {
            row.get(0)
        })
        .expect("fixture queue survives");
    assert_eq!(queue, "Fixture");
    let job: String = connection
        .query_row("SELECT name FROM jobs WHERE id = 'fixture-job'", [], |row| {
            row.get(0)
        })
        .expect("fixture job survives");
    assert_eq!(job, "fixture.bin");
}

#[tokio::test]
async fn every_schema_version_migrates_to_head() {
    for version in 1..=latest_schema() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = copy_fixture(version, dir.path());
        let result = SqliteStore::open(&path);
        result.unwrap_or_else(|error| panic!("fixture schema-v{version} failed to migrate: {error}"));
        // At head the store writes no backup; below it, one must exist.
        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .expect("list dir")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".pre-"))
            .collect();
        if version < latest_schema() {
            assert!(
                backups.iter().any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .ends_with(&format!(".pre-{version}"))
                }),
                "no pre-migration backup for schema-v{version}"
            );
        } else {
            assert!(backups.is_empty(), "head fixture wrote a backup");
        }
        let connection = Connection::open(&path).expect("raw open after migration");
        assert_eq!(
            current_schema(&connection).expect("schema"),
            latest_schema(),
            "fixture schema-v{version} did not reach head"
        );
        assert_sentinel_survives(&path);
    }
}

#[test]
fn restore_backup_recovers_a_newer_schema() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = copy_fixture(1, dir.path());
    // Simulate a database written by a newer engine than this one.
    let backup = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/schema-v1.db");
    std::fs::copy(&backup, SqliteStore::backup_path(&path, 1)).expect("seed backup");
    let connection = Connection::open(&path).expect("raw open");
    connection
        .execute(
            "INSERT INTO refinery_schema_history (version, name, applied_on, checksum) \
             VALUES (?1, 'future', '', '0')",
            [i64::from(latest_schema()) + 1],
        )
        .expect("fake future migration");
    drop(connection);

    restore_backup(&path).expect("restore");

    drop(SqliteStore::open(&path).expect("open restored database"));
    let connection = Connection::open(&path).expect("raw open after restore");
    assert_eq!(current_schema(&connection).expect("schema"), latest_schema());
    assert_sentinel_survives(&path);
}

#[test]
fn migration_on_a_full_disk_refuses_without_migrating() {
    if let Ok(path) = std::env::var("BW_FULL_DISK_DB") {
        let expected: u32 = std::env::var("BW_FULL_DISK_EXPECTED")
            .expect("expected version")
            .parse()
            .expect("version");
        assert!(SqliteStore::open(std::path::Path::new(&path)).is_err());
        let connection = Connection::open(&path).expect("raw open");
        assert_eq!(
            current_schema(&connection).expect("schema"),
            expected,
            "full-disk attempt migrated the database"
        );
        return;
    }
    run_full_disk_child();
}

fn run_full_disk_child() {
    let fixture = fixture_path(1);
    let work = std::env::temp_dir().join(format!("bitwire-fulldisk-{}", std::process::id()));
    std::fs::create_dir_all(&work).expect("create work dir");
    let exe = std::env::current_exe().expect("current exe");
    let script = format!(
        "mount -t tmpfs -o size=1048576 tmpfs {} \
         && cp {} {}/bitwire.db \
         && (dd if=/dev/zero of={}/filler bs=1k count=1024 2>/dev/null || true) \
         && BW_FULL_DISK_DB={}/bitwire.db BW_FULL_DISK_EXPECTED=1 {} \
         migration_on_a_full_disk_refuses_without_migrating --exact",
        work.display(),
        fixture.display(),
        work.display(),
        work.display(),
        work.display(),
        exe.display()
    );
    if std::process::Command::new("unshare")
        .arg("--help")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_err()
    {
        eprintln!("unshare not found; skipping full-disk test");
        return;
    }
    let status = std::process::Command::new("unshare")
        .args(["-rm", "sh", "-c", &script])
        .status()
        .expect("unshare mount namespace");
    assert!(status.success(), "full-disk child failed: {status}");
}
