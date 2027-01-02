//! A network path is refused as a link by every call that takes one, before anything opens it (#464).

use std::sync::Arc;

use bw_core::ports::DriveKind;
use bw_testkit::fakes::{FakeDrives, MemoryStorage};
use serde_json::{Value, json};
use url::Url;

use crate::support::{Peer, Setup, folder};

const UNC: &str = r"\\server\share\a.torrent";
const GONE_JOB: &str = "01HF8Q2K0000000000000000QQ";

fn network_path_at(path: &str) -> Value {
    json!({
        "kind": "unsupported_locator",
        "path": path,
        "rule": { "name": "networkPath" },
    })
}

fn calls(link: &str) -> [(&'static str, Value, &'static str); 6] {
    [
        ("job.add", json!({ "inputs": [link] }), "inputs[0]"),
        (
            "job.add",
            json!({ "inputs": [{ "input": link }] }),
            "inputs[0].input",
        ),
        ("job.checkDuplicates", json!({ "inputs": [link] }), "inputs[0]"),
        (
            "job.previewNames",
            json!({ "inputs": [{ "input": link }] }),
            "inputs[0].input",
        ),
        ("job.probe", json!({ "input": link }), "input"),
        (
            "job.refreshSource",
            json!({ "id": GONE_JOB, "input": link }),
            "input",
        ),
    ]
}

async fn refusals(peer: &mut Peer, link: &str) -> Vec<(String, Value)> {
    let mut answers = Vec::new();
    for (method, params, path) in calls(link) {
        let response = peer.call(method, params).await;
        // `job.checkDuplicates` answers a bad row in place instead of refusing the call.
        let data = if method == "job.checkDuplicates" {
            response.result.expect("answered")["duplicates"][0]["error"]["data"].clone()
        } else {
            response.error.map(|error| error.data).unwrap_or_default()
        };
        answers.push((format!("{method} at {path}"), data));
    }
    answers
}

fn expected(link: &str) -> Vec<(String, Value)> {
    let calls = calls(link).into_iter();
    calls
        .map(|(method, _, path)| (format!("{method} at {path}"), network_path_at(path)))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn every_form_of_a_network_path_is_refused_by_every_call_that_takes_a_link() {
    let mut peer = Peer::ready().await;
    let links = [
        UNC,
        "//server/share/a.torrent",
        r"\\?\UNC\server\share\a.torrent",
        r"\\?\unc\server\share\a.torrent",
        "file://server/share/a.torrent",
        "FILE://Server/share/a.torrent",
    ];

    for link in links {
        assert_eq!(refusals(&mut peer, link).await, expected(link), "{link}");
    }
    assert_eq!(peer.ok("job.list", json!({})).await["jobs"], json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_device_or_nt_object_path_reaching_past_a_local_drive_is_refused() {
    let mut peer = Peer::ready().await;
    let links = [
        r"\\.\C:\..\UNC\evil\share\a.torrent",
        "//./C:/../UNC/evil/share/a.torrent",
        "//?/C:/../UNC/evil/share/a.torrent",
        r"\\?\C:\..\UNC\evil\share\a.torrent",
        r"\??\UNC\server\share\a.torrent",
        "file://ann@server/share/a.torrent",
    ];

    for link in links {
        assert_eq!(refusals(&mut peer, link).await, expected(link), "{link}");
    }
}

/// A peer whose drive `Z:` is mapped from another machine and whose `Q:`
/// the system cannot place.
async fn peer_with_mapped_drives() -> Peer {
    let drives = FakeDrives::default()
        .with('Z', DriveKind::Remote)
        .with('Q', DriveKind::Unknown);
    let setup = Setup {
        drives: Some(Arc::new(drives)),
        ..Setup::default()
    };
    Peer::ready_in(MemoryStorage::default(), setup).await
}

#[tokio::test(start_paused = true)]
async fn a_path_on_a_mapped_network_drive_is_refused() {
    let mut peer = peer_with_mapped_drives().await;

    for link in [r"Z:\a.torrent", "z:/a.torrent", "file:///Z:/a.torrent"] {
        assert_eq!(refusals(&mut peer, link).await, expected(link), "{link}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_path_on_an_unplaced_drive_or_relative_to_a_mapped_one_is_refused() {
    let mut peer = peer_with_mapped_drives().await;

    for link in [
        r"Q:\a.torrent",
        "q:/a.torrent",
        "Q:a.torrent",
        r"Z:share\a.torrent",
    ] {
        assert_eq!(refusals(&mut peer, link).await, expected(link), "{link}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_local_file_as_a_path_or_a_file_url_is_still_taken() {
    let mut peer = Peer::ready().await;
    let file = folder().join("a.torrent");
    let url = Url::from_file_path(&file).expect("an absolute path");
    let localhost = url.as_str().replacen("file:///", "file://localhost/", 1);
    let inputs = json!([file.to_string_lossy(), url.as_str(), localhost]);

    let error = peer.call("job.add", json!({ "inputs": inputs })).await.error;

    // The torrent gate names every input it read as a local torrent file.
    let data = error.map(|error| error.data).unwrap_or_default();
    assert_eq!(
        data,
        json!({ "kind": "invalid_input", "detail": "torrents_unavailable", "inputs": [0, 1, 2] })
    );
}

#[tokio::test(start_paused = true)]
async fn a_drive_letter_path_is_read_as_a_local_file_not_a_url() {
    let mut peer = Peer::ready().await;
    let inputs = json!([r"C:\a.torrent", "c:/a.torrent", "C:/dir/x.torrent"]);

    let error = peer.call("job.add", json!({ "inputs": inputs })).await.error;

    let data = error.map(|error| error.data).unwrap_or_default();
    assert_eq!(
        data,
        json!({ "kind": "invalid_input", "detail": "torrents_unavailable", "inputs": [0, 1, 2] })
    );
}
