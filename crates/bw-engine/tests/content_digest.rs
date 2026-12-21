//! Digests end to end over the real HTTP adapter and SHA-256 verifier: a
//! response whose `Content-Digest` is wrong is fetched again, and the file
//! is placed only once that digest, `Repr-Digest`, and the user's checksum
//! all match.

mod support;

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin};
use bw_core::job::State;
use support::{Download, PATH, SIZE, sha256_hex, until};

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_content_digest_is_fetched_again_before_the_file_is_placed() {
    let download = Download::start(|settings| settings).await;
    let full = format!("bytes=0-{}", SIZE - 1);
    download.server.wrong_content_digest(PATH, &full);
    let hex = sha256_hex(&download.body);
    let user = Checksum::whole_file(Algorithm::Sha256, &hex, ChecksumOrigin::User).expect("checksum");

    let id = download.add(user).await;
    until(|| async { download.state(id).await.is_terminal() }).await;

    assert_eq!(download.state(id).await, State::Complete);
    let probe = Some("bytes=0-0".to_owned());
    assert_eq!(
        download.ranges_asked(),
        [probe, Some(full.clone()), Some(full)],
        "the range was not fetched again at once"
    );
    let file = download.folder.path().join("data.bin");
    assert_eq!(std::fs::read(file).expect("downloaded file"), download.body);
    let job = download.engine.job(id).await.expect("job");
    let origins: Vec<_> = job.checksums.iter().map(|checksum| checksum.origin).collect();
    assert_eq!(origins, [ChecksumOrigin::User, ChecksumOrigin::Header]);
    assert!(
        job.checksums.iter().all(Checksum::is_verified),
        "{:?}",
        job.checksums
    );
}
