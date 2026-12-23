//! The fault server over a raw TCP client, so its faults are observed
//! exactly as sent. Timed faults wait on a manual clock the test moves once
//! the server sleeps on it.

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use bw_core::time::Timestamp;
use bw_testkit::fakes::ManualClock;
use bw_testkit::server::{Fault, FaultServer, Gate, Redirect, Resource};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const BODY: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

async fn get(server: &FaultServer, path: &str, extra: &[(&str, &str)]) -> Reply {
    let url = server.url(path);
    let address = format!("{}:{}", url.host_str().unwrap(), url.port().unwrap());
    let mut stream = TcpStream::connect(address).await.expect("connect");
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n");
    for (name, value) in extra {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.expect("send");
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw).await;
    parse(&raw)
}

fn parse(raw: &[u8]) -> Reply {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("header end");
    let head = std::str::from_utf8(&raw[..split]).expect("ASCII head");
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
    let headers = lines
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    Reply {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

/// Runs `steps` while `reply` comes in, and fails if the reply ends first.
/// No timer bounds the wait: paused time jumps to a pending timer whenever
/// the runtime parks, even while a socket's bytes are still on their way.
async fn alongside<T>(reply: impl Future<Output = T>, steps: impl Future<Output = ()>) -> T {
    let mut reply = pin!(reply);
    tokio::select! {
        biased;
        _ = &mut reply => panic!("the reply ended before the test's steps"),
        () = steps => {}
    }
    reply.await
}

async fn server() -> FaultServer {
    let server = FaultServer::start().await;
    server.serve("/file", Resource::new(BODY));
    server
}

#[tokio::test(start_paused = true)]
async fn serves_whole_bodies_and_ranges() {
    let server = server().await;

    let whole = get(&server, "/file", &[]).await;
    let part = get(&server, "/file", &[("Range", "bytes=10-15")]).await;
    let suffix = get(&server, "/file", &[("Range", "bytes=-4")]).await;

    assert_eq!((whole.status, whole.body.as_slice()), (200, BODY));
    assert_eq!((part.status, part.body.as_slice()), (206, &BODY[10..16]));
    assert_eq!(part.header("content-range"), Some("bytes 10-15/36"));
    assert_eq!(suffix.body, &BODY[32..]);
}

#[tokio::test(start_paused = true)]
async fn unsatisfiable_ranges_get_416() {
    let server = server().await;

    let reply = get(&server, "/file", &[("Range", "bytes=99-")]).await;

    assert_eq!(reply.status, 416);
    assert_eq!(reply.header("content-range"), Some("bytes */36"));
}

#[tokio::test(start_paused = true)]
async fn unknown_paths_get_404_and_requests_are_recorded() {
    let server = server().await;

    let reply = get(&server, "/missing", &[("Range", "bytes=0-1")]).await;

    assert_eq!(reply.status, 404);
    let recorded = server.requests();
    assert_eq!(recorded[0].path, "/missing");
    assert_eq!(recorded[0].range.as_deref(), Some("bytes=0-1"));
}

#[tokio::test(start_paused = true)]
async fn drop_cuts_the_body_short_once() {
    let server = server().await;
    server.inject("/file", Fault::DropAfter(5));

    let dropped = get(&server, "/file", &[]).await;
    let next = get(&server, "/file", &[]).await;

    assert_eq!(dropped.body, &BODY[..5]);
    assert_eq!(dropped.header("content-length"), Some("36"));
    assert_eq!(next.body, BODY);
}

#[tokio::test(start_paused = true)]
async fn stall_pauses_mid_body_until_the_clock_moves() {
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let server = FaultServer::start_on(clock.clone()).await;
    server.serve("/file", Resource::new(BODY));
    let pause = Duration::from_millis(300);
    server.inject("/file", Fault::StallAfter { bytes: 3, pause });

    let release = async {
        let stalled = clock.sleeping(|_| true).await;
        assert_eq!(stalled.due - stalled.started, pause);
        clock.advance(pause);
    };
    let reply = alongside(get(&server, "/file", &[]), release).await;

    assert_eq!(reply.body, BODY);
}

#[tokio::test(start_paused = true)]
async fn a_rate_cap_paces_frames_on_the_clock() {
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let server = FaultServer::start_on(clock.clone()).await;
    let body = vec![7; 3 * 1024];
    server.serve("/file", Resource::new(body.clone()));
    server.limit_rate(Some(1024));

    let release = async {
        for second in 1..=2 {
            let due = Duration::from_secs(second);
            clock.sleeping(|sleeper| sleeper.due == due).await;
            clock.advance_to(due);
        }
    };
    let reply = alongside(get(&server, "/file", &[]), release).await;

    assert_eq!(reply.body, body);
}

/// Stands for bytes still in the kernel when the runtime parks: the body
/// moves on only after paused time has passed any timer a test could set
/// as a bound, and the steps still see the sleep it then makes.
#[tokio::test(start_paused = true)]
async fn steps_alongside_a_reply_wait_however_late_the_server_moves() {
    let clock = Arc::new(ManualClock::new(Timestamp(0)));
    let server = FaultServer::start_on(clock.clone()).await;
    let body = vec![7; 2 * 1024];
    server.serve("/file", Resource::new(body.clone()));
    server.limit_rate(Some(1024));
    let gate = Gate::new();
    let held = Fault::Held {
        after: 0,
        gate: gate.clone(),
    };
    server.inject("/file", held);
    let late = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30 * 24 * 60 * 60)).await;
        gate.open();
    });

    let release = async {
        let second = Duration::from_secs(1);
        clock.sleeping(|sleeper| sleeper.due == second).await;
        clock.advance_to(second);
    };
    let reply = alongside(get(&server, "/file", &[]), release).await;

    assert_eq!(reply.body, body);
    late.await.expect("the gate opened");
}

#[tokio::test(start_paused = true)]
async fn a_held_body_waits_at_the_gate_for_each_frame() {
    let server = server().await;
    let gate = Gate::new();
    server.inject(
        "/file",
        Fault::Held {
            after: 3,
            gate: gate.clone(),
        },
    );

    let release = async {
        gate.held().await;
        gate.release(1);
    };
    let (reply, ()) = tokio::join!(get(&server, "/file", &[]), release);

    assert_eq!(reply.body, BODY);
}

#[tokio::test(start_paused = true)]
async fn held_headers_wait_until_the_gate_opens() {
    let server = server().await;
    let gate = Gate::new();
    server.inject("/file", Fault::HeldHeaders(gate.clone()));

    let open = async {
        gate.held().await;
        gate.open();
    };
    let (reply, ()) = tokio::join!(get(&server, "/file", &[]), open);

    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, BODY);
}

#[tokio::test(start_paused = true)]
async fn wrong_range_shifts_what_is_sent() {
    let server = server().await;
    server.inject("/file", Fault::WrongRange { shift: 2 });

    let reply = get(&server, "/file", &[("Range", "bytes=10-15")]).await;

    assert_eq!(reply.body, &BODY[12..18]);
    assert_eq!(reply.header("content-range"), Some("bytes 12-17/36"));
}

#[tokio::test(start_paused = true)]
async fn changed_etag_makes_if_range_serve_the_whole_body() {
    let server = server().await;
    server.inject("/file", Fault::ChangeEtag("\"v2\"".into()));

    let reply = get(
        &server,
        "/file",
        &[("Range", "bytes=10-15"), ("If-Range", "\"v1\"")],
    )
    .await;

    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("etag"), Some("\"v2\""));
    assert_eq!(reply.body, BODY);
}

#[tokio::test(start_paused = true)]
async fn too_many_requests_carries_retry_after() {
    let server = server().await;
    server.inject(
        "/file",
        Fault::TooManyRequests {
            retry_after: Duration::from_secs(7),
        },
    );

    let reply = get(&server, "/file", &[]).await;

    assert_eq!(reply.status, 429);
    assert_eq!(reply.header("retry-after"), Some("7"));
}

#[tokio::test(start_paused = true)]
async fn corrupt_byte_flips_one_byte() {
    let server = server().await;
    server.inject("/file", Fault::CorruptByte { offset: 12 });

    let reply = get(&server, "/file", &[("Range", "bytes=10-15")]).await;

    let differing: Vec<usize> = (0..6).filter(|&i| reply.body[i] != BODY[10 + i]).collect();
    assert_eq!(differing, [2]);
}

#[tokio::test(start_paused = true)]
async fn ignore_range_and_status_faults() {
    let server = server().await;
    server.inject("/file", Fault::IgnoreRange);
    server.inject("/file", Fault::Status(503));

    let ignored = get(&server, "/file", &[("Range", "bytes=10-15")]).await;
    let failed = get(&server, "/file", &[]).await;

    assert_eq!((ignored.status, ignored.body.as_slice()), (200, BODY));
    assert_eq!(failed.status, 503);
}

#[tokio::test(start_paused = true)]
async fn redirects_answer_with_their_status_and_location_ahead_of_the_resource() {
    let server = server().await;
    for status in [301, 302, 303, 307, 308] {
        server.redirect("/file", Redirect::new(status, "/elsewhere"));

        let reply = get(&server, "/file", &[]).await;

        assert_eq!(reply.status, status);
        assert_eq!(reply.header("location"), Some("/elsewhere"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_redirect_can_point_at_another_server() {
    let server = server().await;
    let other = FaultServer::start().await;
    let target = other.url("/file");
    server.redirect("/go", Redirect::new(302, target.as_str()));

    let reply = get(&server, "/go", &[]).await;

    assert_eq!(reply.header("location"), Some(target.as_str()));
}

#[tokio::test(start_paused = true)]
async fn requests_record_their_headers() {
    let server = server().await;

    get(&server, "/file", &[("Cookie", "id=1"), ("X-Token", "abc")]).await;

    let sent = server.requests().pop().expect("a request");
    assert_eq!(sent.header("cookie"), Some("id=1"));
    assert_eq!(sent.header("X-TOKEN"), Some("abc"));
    assert_eq!(sent.header("authorization"), None);
}
