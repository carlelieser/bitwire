//! A download through the real daemon: RPC in, HTTP from a local server,
//! bytes on disk.

mod support;

use std::time::{Duration, Instant};

use bw_testkit::server::{FaultServer, Resource};
use serde_json::{Value, json};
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
    let added = client
        .call("job.add", json!({ "inputs": [url] }))
        .await
        .expect("job.add");
    let id = added["jobs"][0]["id"].clone();
    let job = wait_until_finished(&mut client, &id).await;

    assert_eq!(job["state"], "complete", "{job}");
    assert_eq!(job["completedBytes"], 200_000);
    let file = config.download_dir.join("report.pdf");
    assert_eq!(std::fs::read(&file).expect("downloaded file"), body);
    assert!(
        !config.download_dir.join("report.pdf.bwpart").exists(),
        "part file left behind"
    );
}

async fn wait_until_finished(client: &mut bw_rpc_client::Client, id: &Value) -> Value {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let job = client
            .call("job.get", json!({ "id": id }))
            .await
            .expect("job.get");
        if job["state"] == "complete" || job["state"] == "failed" {
            return job;
        }
        assert!(Instant::now() < deadline, "job did not finish: {job}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
