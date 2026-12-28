//! `open(route)`: the host files the add's links as an intake document and
//! starts the app with the route; the URLs never travel in argv.

use std::sync::{Arc, Mutex};

use serde_json::json;

use bitwire_nmhost::open;
use bitwire_nmhost::protocol::{HostError, OpenRoute};
use bitwire_nmhost::relay::Host;

use crate::support::{Port, Setup, chromium};

#[tokio::test]
async fn main_and_a_job_open_the_app_with_their_routes() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(chromium()));

    let main = port.ask(json!({ "type": "open", "route": "main" })).await;
    let job = port
        .ask(json!({ "type": "open", "route": "job/01JTEST000000000000000000A" }))
        .await;

    assert_eq!(main["result"], "main");
    assert_eq!(job["result"], "job/01JTEST000000000000000000A");
    assert_eq!(
        *setup.routes.lock().expect("routes lock"),
        vec!["main".to_owned(), "job/01JTEST000000000000000000A".to_owned()]
    );
    assert!(setup.engine.seen("api.hello").is_empty(), "open needs no engine");
    port.close().await;
}

#[tokio::test]
async fn an_add_files_its_links_and_opens_the_file_s_id() {
    let setup = Setup::new();
    let links = vec![
        "https://example.com/a.bin".to_owned(),
        "https://example.com/b.bin".to_owned(),
    ];
    let mut port = Port::start(setup.host(chromium()));

    let opened = port
        .ask(json!({ "type": "open", "route": "add", "links": links }))
        .await;

    let route = opened["result"].as_str().expect("a route").to_owned();
    assert!(route.starts_with("add/"), "{route}");
    let id = route.trim_start_matches("add/");
    assert_eq!(id.len(), 26, "a ULID names the file: {id}");
    assert_eq!(*setup.routes.lock().expect("routes lock"), vec![route.clone()]);
    let file = setup.dir.path().join("intake").join(format!("{id}.json"));
    let document = std::fs::read_to_string(&file).expect("the intake document");
    assert_eq!(document, serde_json::to_string(&links).expect("the links"));
    #[cfg(unix)]
    assert_mode_0600(&file);
    port.close().await;
}

#[cfg(unix)]
fn assert_mode_0600(file: &std::path::Path) {
    use std::os::unix::fs::MetadataExt;
    let mode = std::fs::metadata(file).expect("metadata").mode();
    assert_eq!(mode & 0o777, 0o600, "the intake file is the owner's alone");
}

#[tokio::test]
async fn an_add_without_links_is_refused() {
    let setup = Setup::new();
    let mut port = Port::start(setup.host(chromium()));

    let missing = port.ask(json!({ "type": "open", "route": "add" })).await;
    let empty = port
        .ask(json!({ "type": "open", "route": "add", "links": [] }))
        .await;

    assert_eq!(missing["error"]["kind"], "invalid");
    assert_eq!(empty["error"]["kind"], "invalid");
    assert!(setup.routes.lock().expect("routes lock").is_empty());
    port.close().await;
}

#[tokio::test]
async fn an_add_past_the_bounds_is_refused() {
    let setup = Setup::new();
    let many: Vec<String> = (0..1_001)
        .map(|n| format!("https://example.com/{n}.bin"))
        .collect();
    let wide: Vec<String> = (0..1_000)
        .map(|n| format!("https://example.com/{}{n}", "x".repeat(4_200)))
        .collect();

    let too_many = open::open(
        &OpenRoute::Add,
        Some(&many),
        Some(setup.dir.path()),
        &setup.launch,
    );
    let too_wide = open::open(
        &OpenRoute::Add,
        Some(&wide),
        Some(setup.dir.path()),
        &setup.launch,
    );

    assert!(matches!(too_many, Err(HostError::Invalid(_))), "{too_many:?}");
    assert!(matches!(too_wide, Err(HostError::Invalid(_))), "{too_wide:?}");
    assert!(setup.routes.lock().expect("routes lock").is_empty());
}

#[tokio::test]
async fn an_app_that_cannot_start_is_reported_missing() {
    let setup = Setup::new();
    let routes: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let launch: open::Launch = {
        let routes = Arc::clone(&routes);
        Arc::new(move |route: &str| {
            routes.lock().expect("routes lock").push(route.to_owned());
            Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no app"))
        })
    };
    let host = Host::new(
        chromium(),
        Some(setup.dir.path().to_owned()),
        crate::support::as_engine(&setup.engine),
        launch,
    );
    let mut port = Port::start(host);

    let opened = port.ask(json!({ "type": "open", "route": "main" })).await;

    assert_eq!(opened["error"]["kind"], "app_missing");
    port.close().await;
}
