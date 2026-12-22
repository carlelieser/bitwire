//! Digests end to end over the real HTTP adapter and SHA-256 verifier: a
//! response whose `Content-Digest` is wrong is fetched again, and the file
//! is placed only once that digest, `Repr-Digest`, and the user's checksum
//! all match. A `Content-MD5` the same bytes fail twice is wrong itself,
//! and stops being checked.

mod support;

use bw_app::{Settings, Tuning};
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope};
use bw_core::job::State;
use bw_testkit::server::DigestField;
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

#[tokio::test(flavor = "multi_thread")]
async fn a_content_md5_the_same_bytes_fail_twice_stops_being_checked() {
    let download = Download::serving(
        vec![DigestField::ReprDigest, DigestField::ContentMd5],
        |settings| settings,
    )
    .await;
    let full = format!("bytes=0-{}", SIZE - 1);
    download.server.wrong_content_digest(PATH, &full);
    download.server.wrong_content_digest(PATH, &full);
    let hex = sha256_hex(&download.body);
    let user = Checksum::whole_file(Algorithm::Sha256, &hex, ChecksumOrigin::User).expect("checksum");

    let id = download.add(user).await;
    until(|| async { download.state(id).await.is_terminal() }).await;

    assert_eq!(download.state(id).await, State::Complete);
    let job = download.engine.job(id).await.expect("job");
    assert!(job.ignores_content_digest);
    let piece = job.checksums.last().expect("the failed piece");
    assert_eq!(
        (piece.algorithm.clone(), piece.scope.clone()),
        (Algorithm::Md5, ChecksumScope::Range(0..SIZE))
    );
    assert!(
        job.checksums[0].is_verified(),
        "the user's checksum was not checked"
    );
    let file = download.folder.path().join("data.bin");
    assert_eq!(std::fs::read(file).expect("downloaded file"), download.body);
}

/// The first request asks for the whole file, as no response has given a
/// digest yet; closed at its headers, it takes its connection with it.
/// Pieces are requests of their own, each read to its end, so they all go
/// over one connection after that. Connections are not counted: whether the
/// probe's connection is back in the client's pool by the next request, or
/// a connect the pool started anyway completes, is the client's timing.
#[tokio::test(flavor = "multi_thread")]
async fn every_piece_reuses_one_connection() {
    let download = Download::start(|settings| Settings {
        connections_per_job: 1,
        tuning: Tuning {
            checked_piece: SIZE / 4,
            ..settings.tuning
        },
        ..settings
    })
    .await;
    let hex = sha256_hex(&download.body);
    let user = Checksum::whole_file(Algorithm::Sha256, &hex, ChecksumOrigin::User).expect("checksum");

    let id = download.add(user).await;
    until(|| async { download.state(id).await.is_terminal() }).await;

    assert_eq!(download.state(id).await, State::Complete);
    let piece = SIZE / 4;
    let pieces = (0..4).map(|index| Some(format!("bytes={}-{}", index * piece, (index + 1) * piece - 1)));
    let first = ["bytes=0-0".to_owned(), format!("bytes=0-{}", SIZE - 1)].map(Some);
    let expected: Vec<_> = first.into_iter().chain(pieces).collect();
    assert_eq!(download.ranges_asked(), expected);
    let requests = download.server.requests();
    let over: Vec<u64> = requests.iter().map(|request| request.connection).collect();
    let (closed, pieces) = (over[1], &over[2..]);
    assert!(
        pieces.iter().all(|connection| *connection == pieces[0]),
        "a piece went over a connection of its own: {over:?}"
    );
    assert_ne!(pieces[0], closed, "the closed request's connection was reused");
}
