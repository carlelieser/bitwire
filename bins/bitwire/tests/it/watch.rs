//! `watch` as the command runs: off a terminal it says so and points at the
//! JSON stream; `--json` sends the list first, then the events, and ends on
//! Ctrl-C.

use std::sync::Arc;

use bw_core::api::Request;
use bw_core::job::State;
use serde_json::Value;

use crate::support::library::{Held, job};
use crate::support::schema::violations_of_result;

/// A job id the fake holds, as a real one reads.
const JOB: &str = "01HF8Q2K3M0000000000000001";

#[tokio::test(start_paused = true)]
async fn watch_off_a_terminal_points_at_the_json_stream() {
    let held = Held::answering(Vec::new(), 100, Arc::new(|_| None));

    let ran = held.bitwire(&["watch"]).await;

    assert_eq!(ran.code, 2);
    assert!(ran.err.contains("watch needs a terminal"), "{}", ran.err);
    assert!(
        ran.err.contains("use 'bitwire watch --json' to stream progress"),
        "{}",
        ran.err
    );
}

#[tokio::test(start_paused = true)]
async fn the_json_stream_sends_the_list_first_and_ends_on_ctrl_c() {
    let (sender, mut listener) = tokio::sync::mpsc::channel::<()>(1);
    let first = Arc::new(move |request: &Request| {
        if request.method == "events.subscribe" {
            let _ = sender.try_send(());
        }
        None
    });
    let held = Held::answering(vec![job(JOB, "big.iso", State::Active)], 100, first);

    let child = std::process::Command::new(env!("CARGO_BIN_EXE_bitwire"))
        .arg("watch")
        .arg("--json")
        .args(["--no-spawn", "--data-dir"])
        .arg(held.data_dir())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("start bitwire");
    listener.recv().await.expect("the engine was followed");
    let pid = child.id().to_string();
    std::process::Command::new("kill")
        .args(["-INT", &pid])
        .status()
        .expect("interrupt bitwire");
    let output = tokio::task::spawn_blocking(move || child.wait_with_output())
        .await
        .expect("join the waiter")
        .expect("the output");

    assert_eq!(output.status.code(), Some(130));
    let lines: Vec<Value> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).expect("an NDJSON line"))
        .collect();
    assert!(!lines.is_empty(), "the list came before the interruption");
    assert_eq!(violations_of_result("job.list", &lines[0]), Vec::<String>::new());
    assert_eq!(lines[0]["jobs"][0]["name"], "big.iso");
}
