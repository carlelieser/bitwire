//! A checksum published next to the URL, over the real HTTP adapter: found
//! only while `checksum.sidecar_discovery` is on, within a deadline on the
//! engine's clock, and only over a connection the host's limits allow.

mod support;

use std::time::Duration;

use bw_app::{SIDECAR_DEADLINE, Settings};
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin};
use bw_testkit::server::{Fault, Gate, Redirect, Resource};
use support::{Download, PATH, paths, sha256_hex};

const SIDECAR: &str = "/files/data.bin.sha256";

async fn discovering() -> Download {
    Download::start(|settings| Settings {
        sidecar_discovery: true,
        connections_per_host: 1,
        ..settings
    })
    .await
}

/// What `lookup` gives once the clock passes its deadline, after `ready`
/// completes while it runs; the test fails if the lookup goes on past it.
async fn by_the_deadline<T>(
    download: &Download,
    lookup: impl Future<Output = T>,
    ready: impl Future<Output = ()>,
) -> T {
    let mut lookup = std::pin::pin!(lookup);
    tokio::select! {
        biased;
        _ = &mut lookup => panic!("the lookup ended before the test was ready"),
        () = ready => {}
    }
    download.clock.advance(SIDECAR_DEADLINE);
    tokio::select! {
        biased;
        found = &mut lookup => found,
        () = std::future::ready(()) => panic!("the lookup went on past its deadline"),
    }
}

fn sidecar_resource(text: String) -> Resource {
    Resource::new(text.into_bytes())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_published_checksum_is_read_from_the_sibling_file() {
    let download = Download::start(|settings| Settings {
        sidecar_discovery: true,
        ..settings
    })
    .await;
    let hex = sha256_hex(&download.body);
    download.server.serve(
        "/files/data.bin.sha256",
        sidecar_resource(format!("{hex} *data.bin\n")),
    );

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    let published = published.expect("a published checksum");
    assert_eq!(published.checksum.expected.to_hex(), hex);
    assert_eq!(published.checksum.origin, ChecksumOrigin::Sidecar);
    assert_eq!(published.url, download.server.url("/files/data.bin.sha256"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_in_the_folder_is_read_when_no_sibling_answers() {
    let download = Download::start(|settings| Settings {
        sidecar_discovery: true,
        ..settings
    })
    .await;
    let hex = sha256_hex(&download.body);
    let other = sha256_hex(b"another file");
    let sums = format!("{other}  other.bin\n{hex}  data.bin\n");
    download.server.serve("/files/SHA256SUMS", sidecar_resource(sums));

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    assert_eq!(published.map(|found| found.checksum.expected.to_hex()), Some(hex));
    assert_eq!(paths(&download.server), [SIDECAR, "/files/SHA256SUMS"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_looked_for_while_discovery_is_off() {
    let download = Download::start(|settings| settings).await;
    let hex = sha256_hex(&download.body);
    download
        .server
        .serve("/files/data.bin.sha256", sidecar_resource(format!("{hex}\n")));

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    assert_eq!(published, None);
    assert!(download.server.requests().is_empty(), "a request went out");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sidecar_longer_than_its_limit_is_not_read() {
    let download = Download::start(|settings| Settings {
        sidecar_discovery: true,
        ..settings
    })
    .await;
    let hex = sha256_hex(&download.body);
    let padded = format!("{hex}  data.bin\n{}", "#\n".repeat(32 * 1024));
    download
        .server
        .serve("/files/data.bin.sha256", sidecar_resource(padded));

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    assert_eq!(published, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sidecar_that_never_answers_publishes_nothing_by_the_deadline() {
    let download = discovering().await;
    let gate = Gate::new();
    download.server.inject(SIDECAR, Fault::HeldHeaders(gate.clone()));

    let input = download.locator(PATH);
    let lookup = download.engine.published_checksum(&input);
    let published = by_the_deadline(&download, lookup, gate.held()).await;

    assert_eq!(published, None);
    assert_eq!(
        paths(&download.server),
        [SIDECAR],
        "the lookup went on past its deadline"
    );
    gate.open();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_retry_after_from_a_sidecar_quiets_the_host() {
    let download = discovering().await;
    let retry_after = Duration::from_secs(60);
    download
        .server
        .serve(SIDECAR, sidecar_resource("no checksum here\n".to_owned()));
    download
        .server
        .inject(SIDECAR, Fault::TooManyRequests { retry_after });

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    assert_eq!(published, None);
    assert_eq!(
        paths(&download.server),
        [SIDECAR],
        "a request went to a quiet host"
    );
}

/// The host allows one connection, and a download holds it.
#[tokio::test(flavor = "multi_thread")]
async fn a_sidecar_waits_for_a_free_connection_to_its_host() {
    let download = discovering().await;
    let gate = Gate::new();
    download.server.inject(
        PATH,
        Fault::Held {
            after: 0,
            gate: gate.clone(),
        },
    );
    let user = Checksum::whole_file(
        Algorithm::Sha256,
        &sha256_hex(&download.body),
        ChecksumOrigin::User,
    );
    download.add(user.expect("checksum")).await;
    gate.held().await;
    let asked = paths(&download.server).len();

    let input = download.locator(PATH);
    let lookup = download.engine.published_checksum(&input);
    let published = by_the_deadline(&download, lookup, tokio::task::yield_now()).await;

    assert_eq!(published, None);
    assert_eq!(
        paths(&download.server)[asked..],
        [] as [&str; 0],
        "over the host's limit"
    );
    gate.open();
}

/// The sidecar answers from elsewhere; its checksum is labelled with the
/// file that answered, not the one asked for.
#[tokio::test(flavor = "multi_thread")]
async fn a_redirected_sidecar_is_labelled_with_the_file_that_answered() {
    let download = discovering().await;
    let mirror = "/mirror/data.bin.sha256";
    let hex = sha256_hex(&download.body);
    download
        .server
        .serve(mirror, sidecar_resource(format!("{hex}  data.bin\n")));
    download.server.redirect(SIDECAR, Redirect::new(302, mirror));

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    let published = published.expect("a published checksum");
    assert_eq!(published.url, download.server.url(mirror));
}
