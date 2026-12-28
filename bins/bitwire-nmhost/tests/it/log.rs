//! The host's log: `<data_dir>/logs/nmhost.log`, one line per thing worth
//! remembering, naming a job's id and the words only.

use std::sync::Arc;

use bw_core::api::ErrorKind;
use serde_json::json;

use bitwire_nmhost::open;
use bitwire_nmhost::relay::Host;

use crate::support::fake_engine::FakeEngine;
use crate::support::{Port, Setup, chromium};

const URL: &str = "https://example.com/a.bin";

fn log_of(setup: &Setup) -> Vec<String> {
    let path = setup.dir.path().join("logs").join("nmhost.log");
    std::fs::read_to_string(path)
        .expect("the log")
        .lines()
        .map(|line| line.split_once(' ').map_or("", |(_, line)| line).to_owned())
        .collect()
}

#[tokio::test]
async fn a_capture_names_the_job_it_added_and_the_port_closing_is_remembered() {
    let setup = Setup::new();
    setup
        .engine
        .result("job.add", json!({ "ids": ["01JTEST000000000000000000A"] }));
    let mut port = Port::start(setup.host(chromium()));

    port.ask(json!({ "type": "hello", "protocol": 1 })).await;
    port.ask(json!({ "type": "capture", "inputs": [{ "input": URL }] }))
        .await;
    port.ask(json!({ "type": "open", "route": "main" })).await;
    port.close().await;

    assert_eq!(
        log_of(&setup),
        vec![
            "added the job 01JTEST000000000000000000A".to_owned(),
            "opened main".to_owned(),
            "the port closed".to_owned(),
        ]
    );
}

#[tokio::test]
async fn a_failed_call_names_the_method_and_the_reason() {
    let setup = Setup::new();
    setup
        .engine
        .refuse("job.add", ErrorKind::Duplicate, "a download has this link");
    let mut port = Port::start(setup.host(chromium()));

    port.ask(json!({ "type": "hello", "protocol": 1 })).await;
    port.ask(json!({ "type": "capture", "inputs": [{ "input": URL }] }))
        .await;
    port.close().await;

    assert_eq!(
        log_of(&setup),
        vec![
            "the call to job.add failed: duplicate: a download has this link".to_owned(),
            "the port closed".to_owned(),
        ]
    );
}

#[tokio::test]
async fn the_log_file_is_the_owner_s_alone() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(chromium()));
    port.ask(json!({ "type": "hello", "protocol": 1 })).await;
    port.close().await;

    let path = setup.dir.path().join("logs").join("nmhost.log");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let mode = std::fs::metadata(&path).expect("metadata").mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert!(log_of(&setup).contains(&"the port closed".to_owned()));
}

#[tokio::test]
async fn a_host_with_no_data_folder_writes_no_log_and_still_answers_open() {
    let setup = Setup::new();
    let engine = Arc::new(FakeEngine::new());
    let launch: open::Launch = Arc::new(|_: &str| Ok(()));
    let host = Host::new(chromium(), None, engine, launch);
    let mut port = Port::start(host);

    let opened = port.ask(json!({ "type": "open", "route": "main" })).await;

    assert_eq!(opened["result"], "main");
    port.close().await;
    assert!(!setup.dir.path().join("logs").exists());
}
