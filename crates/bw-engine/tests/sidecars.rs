//! A checksum published next to the URL, over the real HTTP adapter: found
//! only while `checksum.sidecar_discovery` is on.

mod support;

use bw_app::Settings;
use bw_core::checksum::ChecksumOrigin;
use bw_testkit::server::Resource;
use support::{Download, PATH, sha256_hex};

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
    let paths: Vec<String> = download
        .server
        .requests()
        .into_iter()
        .map(|request| request.path)
        .collect();
    assert_eq!(paths, ["/files/data.bin.sha256", "/files/SHA256SUMS"]);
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
