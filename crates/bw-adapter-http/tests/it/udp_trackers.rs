//! Announces to UDP trackers (BEP 15): connect then announce, a lost
//! datagram is sent again after its wait, an error is the tracker's
//! refusal, and a tracker on this computer is never contacted.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_http::Reach;
use bw_core::ports::TrackerPort;
use bw_core::time::Timestamp;
use bw_core::torrent::announce::TrackerErrorKind;
use bw_testkit::fakes::ManualClock;
use tokio::net::UdpSocket;
use url::Url;

use crate::support::trackers::{client, on_clock, started};

const CONNECTION: [u8; 8] = *b"\x01\x02\x03\x04\x05\x06\x07\x08";

/// How the test tracker answers each datagram it receives.
#[derive(Clone, Copy)]
enum Answer {
    Reply,
    Ignore,
    Error,
}

/// A UDP tracker on loopback answering in `script`'s order, then
/// replying; it returns every datagram it received.
async fn tracker(script: Vec<Answer>) -> (Url, tokio::task::JoinHandle<Vec<Vec<u8>>>) {
    let socket = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
    let url = Url::parse(&format!("udp://{}/announce", socket.local_addr().expect("addr"))).expect("url");
    let task = tokio::spawn(async move { serve(socket, script).await });
    (url, task)
}

async fn serve(socket: UdpSocket, script: Vec<Answer>) -> Vec<Vec<u8>> {
    let mut received = Vec::new();
    let mut answers = script.into_iter();
    while received.len() < 8 {
        let mut buffer = [0; 2048];
        let (length, from) = socket.recv_from(&mut buffer).await.expect("recv");
        let datagram = buffer[..length].to_vec();
        let is_announce = datagram[8..12] == 1_u32.to_be_bytes();
        received.push(datagram.clone());
        if let Some(reply) = answer(answers.next().unwrap_or(Answer::Reply), &datagram) {
            socket.send_to(&reply, from).await.expect("send");
        }
        if is_announce {
            break;
        }
    }
    received
}

fn answer(answer: Answer, datagram: &[u8]) -> Option<Vec<u8>> {
    let transaction = &datagram[12..16];
    let is_connect = datagram[8..12] == 0_u32.to_be_bytes();
    let mut reply = Vec::new();
    match (answer, is_connect) {
        (Answer::Ignore, _) => return None,
        (Answer::Error, _) => reply.extend_from_slice(&3_u32.to_be_bytes()),
        (Answer::Reply, true) => reply.extend_from_slice(&0_u32.to_be_bytes()),
        (Answer::Reply, false) => reply.extend_from_slice(&1_u32.to_be_bytes()),
    }
    reply.extend_from_slice(transaction);
    match (answer, is_connect) {
        (Answer::Error, _) => reply.extend_from_slice(b"torrent not registered"),
        (_, true) => reply.extend_from_slice(&CONNECTION),
        (_, false) => {
            reply.extend_from_slice(b"\x00\x00\x07\x08\x00\x00\x00\x02\x00\x00\x00\x03");
            reply.extend_from_slice(b"\xcb\x00\x71\x07\x1a\xe1");
        }
    }
    Some(reply)
}

#[tokio::test]
async fn an_announce_connects_then_reads_the_reply() {
    let (url, served) = tracker(Vec::new()).await;

    let reply = client(Reach::Anywhere)
        .announce(&url, &started())
        .await
        .expect("reply");

    assert_eq!(reply.interval, Duration::from_secs(1800));
    assert_eq!((reply.leechers, reply.seeders), (Some(2), Some(3)));
    assert_eq!(
        reply.peers,
        ["203.0.113.7:6881".parse::<SocketAddr>().expect("peer")]
    );
    let received = served.await.expect("served");
    assert_eq!(received.len(), 2);
    assert_eq!(
        &received[1][..8],
        &CONNECTION,
        "the announce uses the connection id"
    );
    assert_eq!(&received[1][16..36], &[0xab; 20]);
    assert_eq!(&received[1][80..84], &2_u32.to_be_bytes(), "started");
}

/// The order is set by the clock: the second connect is sent only once
/// the test moves the clock past the first one's 15 s wait.
#[tokio::test]
async fn a_lost_datagram_is_sent_again_after_its_wait() {
    let (url, served) = tracker(vec![Answer::Ignore]).await;
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let tracker = on_clock(Reach::Anywhere, clock.clone());
    let announcing = tokio::spawn(async move { tracker.announce(&url, &started()).await });

    let first = clock.sleeping(|_| true).await;
    assert_eq!(first.due - first.started, Duration::from_secs(15));
    clock.advance(Duration::from_secs(15));

    assert!(announcing.await.expect("announce").is_ok());
    let received = served.await.expect("served");
    assert_eq!(received.len(), 3, "connect, connect again, announce");
}

#[tokio::test]
async fn an_error_is_the_trackers_refusal() {
    let (url, _served) = tracker(vec![Answer::Reply, Answer::Error]).await;

    let error = client(Reach::Anywhere)
        .announce(&url, &started())
        .await
        .expect_err("refused");

    assert_eq!(
        (error.kind, error.message.as_str()),
        (TrackerErrorKind::Refused, "torrent not registered")
    );
}

#[tokio::test]
async fn a_tracker_on_this_computer_is_not_contacted() {
    let socket = UdpSocket::bind("127.0.0.1:0").await.expect("bind");
    let port = socket.local_addr().expect("addr").port();
    for host in ["127.0.0.1", "localhost", "[::1]"] {
        let url = Url::parse(&format!("udp://{host}:{port}")).expect("url");
        let error = client(Reach::Public).announce(&url, &started()).await;
        assert_eq!(
            error.map(drop).map_err(|error| error.kind),
            Err(TrackerErrorKind::NotPublic),
            "{host}"
        );
    }
    let mut buffer = [0; 64];
    assert!(socket.try_recv_from(&mut buffer).is_err(), "nothing was sent");
}
