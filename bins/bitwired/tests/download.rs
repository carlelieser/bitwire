//! A download through the real daemon: RPC in, HTTP from a local server,
//! bytes on disk.

mod support;

use std::time::Duration;

use bw_core::api::add::{AddOptions, AddParams, OnDuplicate};
use bw_core::api::events::SubscribeParams;
use bw_core::api::job::JobState;
use bw_rpc_client::{Client, Event};
use bw_testkit::server::{FaultServer, Resource};
use support::{Daemon, client_info, config_in, connect, spawn};

#[tokio::test]
async fn bitwired_downloads_an_added_url_to_disk() {
    let server = FaultServer::start().await;
    let body: Vec<u8> = (0..200_000u32).map(|index| (index % 251) as u8).collect();
    server.serve("/files/report.pdf", Resource::new(body.clone()));
    let dir = tempfile::tempdir().expect("temp dir");
    let config = config_in(dir.path());
    let _daemon = Daemon(spawn(&config));
    let (mut client, token) = connect(&config).await;
    client.hello(&token, client_info()).await.expect("hello");

    let url = server.url("/files/report.pdf").to_string();
    let kinds = Some(vec!["job.state".to_owned()]);
    client
        .subscribe(&SubscribeParams { kinds })
        .await
        .expect("subscribe");
    let params = AddParams {
        inputs: vec![url],
        options: AddOptions::default(),
        on_duplicate: OnDuplicate::default(),
    };
    let added = client.job_add(&params).await.expect("job.add");
    let finished = wait_until_finished(&mut client, &added.jobs[0].id).await;
    let job = client.job_get(&added.jobs[0].id).await.expect("job.get");

    assert_eq!(finished, JobState::Complete);
    assert_eq!(job.completed_bytes, 200_000);
    let file = config.download_dir.join("report.pdf");
    assert_eq!(std::fs::read(&file).expect("downloaded file"), body);
    assert!(
        !config.download_dir.join("report.pdf.bwpart").exists(),
        "part file left behind"
    );
}

/// The state the job ends in, from its `job.state` events.
async fn wait_until_finished(client: &mut Client, id: &str) -> JobState {
    let wait = async {
        loop {
            let Event::JobState(change) = client.next_event().await.expect("event") else {
                continue;
            };
            let is_final = matches!(change.job.state, JobState::Complete | JobState::Failed);
            if change.id == id && is_final {
                return change.job.state;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), wait)
        .await
        .expect("job finished in time")
}
