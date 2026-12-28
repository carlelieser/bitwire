//! `hello` agrees the relay protocol version, and the first engine message
//! connects: the capture token, the `capture` scope, and `capture.connect`.

use std::future::Future;
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use bw_rpc_client::Client;
use serde_json::json;

use bitwire_nmhost::engine;
use bitwire_nmhost::open;
use bitwire_nmhost::relay::Host;

use crate::support::{ENGINE_VERSION, Port, Setup, chromium, firefox};

fn hello() -> serde_json::Value {
    json!({ "type": "hello", "protocol": 1 })
}

#[tokio::test]
async fn hello_agrees_the_version_and_notes_the_browser() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(chromium()));

    let reply = port.ask(hello()).await;

    assert_eq!(reply["result"]["protocol"], 1);
    assert_eq!(reply["result"]["engine"], ENGINE_VERSION);
    assert!(reply["result"]["app"].is_string());
    assert_eq!(
        setup.engine.seen("capture.connect"),
        vec![json!({ "browser": "chromium", "extensionId": "ddidigbhgbhojngjhfgjbeamahpablfc" })]
    );
    port.close().await;
}

#[tokio::test]
async fn a_firefox_extension_notes_itself_as_firefox() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(firefox()));

    port.ask(hello()).await;

    assert_eq!(
        setup.engine.seen("capture.connect"),
        vec![json!({ "browser": "firefox", "extensionId": "bitwire@io.github.carlelieser" })]
    );
    port.close().await;
}

#[tokio::test]
async fn a_host_with_no_engine_answers_unreachable() {
    let setup = Setup::new();
    let host = Host::new(
        chromium(),
        Some(setup.dir.path().to_owned()),
        Arc::new(NoEngine),
        silent(),
    );
    let mut port = Port::start(host);

    let reply = port.ask(hello()).await;

    assert_eq!(reply["error"]["kind"], "unreachable");
    port.close().await;
}

#[tokio::test]
async fn the_engine_connection_is_held_for_the_whole_port() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(chromium()));

    port.ask(hello()).await;
    port.ask(json!({ "type": "getSettings" })).await;
    port.ask(json!({ "type": "getSettings" })).await;

    assert_eq!(setup.engine.seen("api.hello").len(), 1);
    assert_eq!(setup.engine.connections(), 1);
    assert_eq!(setup.engine.seen("capture.connect").len(), 1);
    port.close().await;
}

#[tokio::test]
async fn a_new_connection_is_made_after_one_fails() {
    let setup = Setup::new();
    let flaky = Arc::new(Flaky::new(Arc::clone(&setup.engine)));
    let host = Host::new(
        chromium(),
        Some(setup.dir.path().to_owned()),
        crate::support::as_engine(&flaky),
        silent(),
    );
    let mut port = Port::start(host);

    let refused = port.ask(hello()).await;
    assert_eq!(refused["error"]["kind"], "unreachable");
    flaky.up();
    let agreed = port.ask(hello()).await;
    assert_eq!(agreed["result"]["engine"], ENGINE_VERSION);

    assert_eq!(setup.engine.seen("api.hello").len(), 1);
    port.close().await;
}

fn silent() -> open::Launch {
    Arc::new(|_: &str| Ok(()))
}

struct NoEngine;

impl engine::Engine for NoEngine {
    fn connect<'a>(
        &self,
        _data_dir: &'a Path,
    ) -> Pin<Box<dyn Future<Output = io::Result<Client>> + Send + 'a>> {
        Box::pin(async { Err(io::Error::new(io::ErrorKind::NotFound, "no engine")) })
    }
}

/// The fake engine, refusing connections until the test lets it.
struct Flaky {
    inner: Arc<crate::support::fake_engine::FakeEngine>,
    up: Mutex<bool>,
}

impl Flaky {
    fn new(inner: Arc<crate::support::fake_engine::FakeEngine>) -> Self {
        Self {
            inner,
            up: Mutex::new(false),
        }
    }

    fn up(&self) {
        *self.up.lock().expect("up lock") = true;
    }
}

impl engine::Engine for Flaky {
    fn connect<'a>(
        &self,
        data_dir: &'a Path,
    ) -> Pin<Box<dyn Future<Output = io::Result<Client>> + Send + 'a>> {
        let inner = Arc::clone(&self.inner);
        let is_up = *self.up.lock().expect("up lock");
        Box::pin(async move {
            if is_up {
                inner.connect(data_dir).await
            } else {
                Err(io::Error::new(io::ErrorKind::NotFound, "no engine"))
            }
        })
    }
}
