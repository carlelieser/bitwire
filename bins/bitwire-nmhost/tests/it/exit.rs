//! How the run ends: the port closing, and a frame the host cannot read.

use serde_json::json;

use bitwire_nmhost::relay::{Exit, Host};

use crate::support::{Port, Setup, chromium};

#[tokio::test]
async fn the_port_closing_ends_the_run_with_success() {
    let setup = Setup::new();
    let port = Port::start(setup.host(chromium()));
    assert!(matches!(port.close().await, Exit::Closed));
}

#[tokio::test]
async fn a_frame_that_is_not_a_request_ends_the_run_with_a_protocol_error() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(chromium()));
    port.send_header(7).await;
    port.send_raw(b"not JSON").await;
    assert!(matches!(port.close().await, Exit::Protocol));
}

#[tokio::test]
async fn a_frame_over_the_limit_ends_the_run_with_a_protocol_error() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(chromium()));
    port.send_header(2 * 1024 * 1024).await;
    assert!(matches!(port.close().await, Exit::Protocol));
}

#[tokio::test]
async fn a_truncated_frame_ends_the_run_with_a_protocol_error() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(chromium()));
    port.send_header(100).await;
    port.send_raw(b"12345").await;
    assert!(matches!(port.close().await, Exit::Protocol));
}

#[tokio::test]
async fn a_host_with_no_data_folder_still_answers_open() {
    let engine = std::sync::Arc::new(crate::support::fake_engine::FakeEngine::new());
    let launch: bitwire_nmhost::open::Launch = std::sync::Arc::new(|_: &str| Ok(()));
    let host = Host::new(chromium(), None, crate::support::as_engine(&engine), launch);
    let mut port = Port::start(host);
    let opened = port.ask(json!({ "type": "open", "route": "main" })).await;
    assert_eq!(opened["result"], "main");
    assert!(matches!(port.close().await, Exit::Closed));
}
