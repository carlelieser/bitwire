//! Ctrl-C ends `get` as an interruption: the download is cancelled, its
//! partial file deleted unless `--keep-partial` says to keep it, and the
//! command exits 130.

use std::sync::Arc;

use bw_core::api::Request;
use serde_json::json;

use crate::support::library::{Held, Seen};

const LINK: &str = "https://example.com/big.iso";
/// The id the fake gives the first download it adds.
const ID: &str = "01KAAAAAAAAAAAAAAAAAAAA000";

/// Runs the real program against the fake and interrupts it once the
/// download is watched, as Ctrl-C does.
async fn interrupted(flags: &[&str]) -> (std::process::Output, Seen) {
    let (sender, mut listener) = tokio::sync::mpsc::channel::<()>(1);
    let first = Arc::new(move |request: &Request| {
        if request.method == "events.subscribe" {
            let _ = sender.try_send(());
        }
        None
    });
    let serving = Held::answering(Vec::new(), 100, first);
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_bitwire"))
        .arg("get")
        .arg(LINK)
        .args(flags)
        .args(["--no-spawn", "--data-dir"])
        .arg(serving.data_dir())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("start bitwire");
    listener.recv().await.expect("the download is watched");
    let pid = child.id().to_string();
    std::process::Command::new("kill")
        .args(["-INT", &pid])
        .status()
        .expect("interrupt bitwire");
    let output = tokio::task::spawn_blocking(move || child.wait_with_output())
        .await
        .expect("join the waiter")
        .expect("the output");
    (output, serving.seen.clone())
}

#[tokio::test(start_paused = true)]
async fn ctrl_c_cancels_the_download_and_exits_130() {
    let (output, seen) = interrupted(&[]).await;

    assert_eq!(output.status.code(), Some(130));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "Cancelled.\n");
    assert_eq!(seen.params_of("job.remove"), [json!({ "ids": [ID] })]);
}

#[tokio::test(start_paused = true)]
async fn keep_partial_leaves_the_partial_file_to_the_person() {
    let (output, seen) = interrupted(&["--keep-partial"]).await;

    assert_eq!(output.status.code(), Some(130));
    assert_eq!(
        seen.params_of("job.remove"),
        [json!({ "ids": [ID], "deleteData": false })]
    );
}
