//! What the tests share: a raw TCP client for the fault server, so its
//! faults are observed exactly as sent, a way to run a test's steps while
//! a reply comes in, a swarm job's setup (`swarm`), and its part store
//! across crashes (`part_store`).

pub mod part_store;
pub mod swarm;

use std::future::Future;
use std::pin::pin;

use bw_testkit::server::FaultServer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub async fn get(server: &FaultServer, path: &str, extra: &[(&str, &str)]) -> Reply {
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
pub async fn alongside<T>(reply: impl Future<Output = T>, steps: impl Future<Output = ()>) -> T {
    let mut reply = pin!(reply);
    tokio::select! {
        biased;
        _ = &mut reply => panic!("the reply ended before the test's steps"),
        () = steps => {}
    }
    reply.await
}
