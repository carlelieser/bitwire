//! Regenerates `tests/fixtures/schema-v*.db`: one database per schema
//! version, built with refinery itself so the recorded checksums match.
//! Run from the crate root:
//! `cargo run --example gen-fixtures`

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use refinery::Target;
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;

mod embedded {
    refinery::embed_migrations!("migrations");
}

fn main() -> ExitCode {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    fs::create_dir_all(&out).expect("create fixtures dir");
    let work = tempfile_dir();
    for version in 1..=bw_store_sqlite::latest_schema() {
        let path = work.join(format!("schema-v{version}.db"));
        let mut connection = Connection::open(&path).expect("open");
        connection
            .create_scalar_function("bw_search_words", 2, FunctionFlags::SQLITE_UTF8, |_| {
                Ok(String::new())
            })
            .expect("search words");
        connection
            .create_scalar_function("bw_sort_name", 1, FunctionFlags::SQLITE_UTF8, |_| {
                Ok(String::new())
            })
            .expect("sort name");
        embedded::migrations::runner()
            .set_target(Target::Version(i32::try_from(version).expect("version fits i32")))
            .run(&mut connection)
            .expect("migrate to target version");
        connection
            .execute(
                "INSERT INTO queues (id, name, max_active) VALUES ('fixture-queue', 'Fixture', 1)",
                [],
            )
            .expect("queue");
        connection
            .execute(
                "INSERT INTO jobs (id, queue_id, name, input, state, created_at) \
                 VALUES ('fixture-job', 'fixture-queue', 'fixture.bin', \
                         'https://example.com/fixture.bin', 'queued', 0)",
                [],
            )
            .expect("job");
        drop(connection);
        fs::copy(&path, out.join(format!("schema-v{version}.db"))).expect("copy fixture");
    }
    println!(
        "wrote fixtures for schemas 1..={}",
        bw_store_sqlite::latest_schema()
    );
    ExitCode::SUCCESS
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bitwire-gen-fixtures-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create work dir");
    dir
}
