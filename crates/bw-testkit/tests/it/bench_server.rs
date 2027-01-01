use std::sync::Arc;
use std::time::Duration;

use bw_core::ports::ClockPort;
use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use bw_testkit::server::{FaultServer, Generated, Link, SourceCount};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ProtocolVersion, RootCertStore, SupportedProtocolVersion};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::support::{alongside, get};

const CONTENT: Generated = Generated { seed: 7, len: 5000 };

#[test]
fn generated_bytes_depend_only_on_the_seed_and_the_offset() {
    let whole = CONTENT.read(0..5000);
    let mut joined = CONTENT.read(0..37).to_vec();
    joined.extend_from_slice(&CONTENT.read(37..5000));
    let other = Generated { seed: 8, ..CONTENT };

    assert_eq!(whole.len(), 5000);
    assert_eq!(joined, whole);
    assert_ne!(other.read(0..64), whole.slice(0..64));
    assert_eq!(CONTENT.read(4990..9000), whole.slice(4990..));
}

#[test]
fn the_digest_is_the_sha256_of_every_byte() {
    let content = Generated {
        seed: 3,
        len: 3 * 1024 * 1024 + 5,
    };

    let expected = Sha256::digest(content.read(0..content.len));
    let hex: String = expected.iter().map(|byte| format!("{byte:02x}")).collect();

    assert_eq!(content.sha256(), hex);
}

#[tokio::test(start_paused = true)]
async fn generated_content_is_served_whole_and_by_range() {
    let server = FaultServer::start().await;
    server.serve_generated("/g", CONTENT);

    let whole = get(&server, "/g", &[]).await;
    let part = get(&server, "/g", &[("Range", "bytes=1000-1999")]).await;
    let beyond = get(&server, "/g", &[("Range", "bytes=9000-")]).await;

    assert_eq!(
        (whole.status, whole.body.as_slice()),
        (200, &CONTENT.read(0..5000)[..])
    );
    assert_eq!(
        (part.status, part.body.as_slice()),
        (206, &CONTENT.read(1000..2000)[..])
    );
    assert_eq!(part.header("content-range"), Some("bytes 1000-1999/5000"));
    assert_eq!(beyond.status, 416);
}

#[test]
fn a_link_sends_at_its_rate_once_its_burst_is_spent() {
    let clock = ManualClock::new(Timestamp(0));
    let start = clock.now();
    let mut link = Link::new(1_000_000, 64 * 1024);

    let mut now = start;
    for _ in 0..64 {
        now += link.take(now, 16 * 1024);
    }

    let bytes_past_burst = 64 * 16 * 1024 - 64 * 1024;
    assert_eq!(now - start, Duration::from_micros(bytes_past_burst));
}

#[test]
fn senders_at_one_moment_share_the_link() {
    let clock = ManualClock::new(Timestamp(0));
    let now = clock.now();
    let mut link = Link::new(1000, 0);

    let waits: Vec<u64> = (0..4).map(|_| link.take(now, 1000).as_secs()).collect();

    assert_eq!(waits, [1, 2, 3, 4]);
}

#[test]
fn an_idle_link_fills_only_to_its_burst() {
    let clock = ManualClock::new(Timestamp(0));
    let start = clock.now();
    let mut link = Link::new(1000, 100);

    let first = link.take(start, 100);
    let after_idling = link.take(start + Duration::from_secs(10), 200);

    assert_eq!(first, Duration::ZERO);
    assert_eq!(after_idling, Duration::from_millis(100));
}

#[tokio::test(start_paused = true)]
async fn a_corrupt_generated_body_flips_a_byte() {
    let server = FaultServer::start().await;
    server.serve_generated("/g", CONTENT);
    server.set_corrupt_generated(true);

    let reply = get(&server, "/g", &[]).await;

    assert_eq!(reply.status, 200);
    assert_ne!(reply.body.as_slice(), &CONTENT.read(0..5000)[..]);
    let mut diffs = 0;
    for (got, want) in reply.body.iter().zip(CONTENT.read(0..5000).iter()) {
        if got != want {
            diffs += 1;
        }
    }
    assert_eq!(diffs, 1);
}

#[tokio::test(start_paused = true)]
async fn a_shaped_body_waits_on_the_clock_and_counts_its_source() {
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let server = FaultServer::start_on(clock.clone()).await;
    let content = Generated {
        seed: 1,
        len: 32 * 1024,
    };
    server.serve_generated("/g", content);
    server.shape_link(Some(Link::new(16 * 1024, 16 * 1024)));

    let release = async {
        let second = Duration::from_secs(1);
        clock.sleeping(|sleeper| sleeper.due == second).await;
        assert_eq!(server.connections().pacing, 1);
        assert_eq!(server.sources()["/g"].bytes, 16 * 1024);
        assert_eq!(server.connections().body_bytes, 16 * 1024);
        clock.advance_to(second);
    };
    let reply = alongside(get(&server, "/g", &[]), release).await;

    assert_eq!(reply.body, content.read(0..content.len));
    let counted = SourceCount {
        bytes: 32 * 1024,
        attempts: vec![Duration::ZERO],
    };
    assert_eq!(server.sources()["/g"], counted);
}

#[tokio::test(start_paused = true)]
async fn the_bench_server_speaks_tls_1_3_alone_and_offers_h2_when_asked() {
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let plain = FaultServer::start_bench(clock.clone(), false).await;
    let h2 = FaultServer::start_bench(clock, true).await;

    let tls13 = Some(ProtocolVersion::TLSv1_3);
    assert_eq!(
        handshake(&plain, &rustls::version::TLS13).await,
        Some((tls13, b"http/1.1".to_vec()))
    );
    assert_eq!(
        handshake(&h2, &rustls::version::TLS13).await,
        Some((tls13, b"h2".to_vec()))
    );
    assert_eq!(handshake(&plain, &rustls::version::TLS12).await, None);
}

async fn handshake(
    server: &FaultServer,
    version: &'static SupportedProtocolVersion,
) -> Option<(Option<ProtocolVersion>, Vec<u8>)> {
    let mut roots = RootCertStore::empty();
    roots
        .add(server.root_certificate().expect("HTTPS"))
        .expect("root");
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[version])
        .expect("TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    let port = server.url("/").port().expect("port");
    let tcp = TcpStream::connect(("127.0.0.1", port)).await.expect("connect");
    let name = ServerName::try_from("localhost").expect("name");
    let stream = TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
        .ok()?;
    let connection = stream.get_ref().1;
    let alpn = connection.alpn_protocol().expect("ALPN").to_vec();
    Some((connection.protocol_version(), alpn))
}
