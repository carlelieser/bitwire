//! A UDP tracker in memory: it answers each datagram it receives as its
//! script says, then with plain replies, and keeps what it received.

use std::collections::VecDeque;
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bw_adapter_http::TrackerSocket;
use bw_core::torrent::announce::udp::MAX_DATAGRAM_BYTES;
use tokio::sync::Notify;

pub const CONNECTION: [u8; 8] = *b"\x01\x02\x03\x04\x05\x06\x07\x08";

/// The peer a plain announce reply names, and the one a stray reply does.
pub const PEER: &str = "8.8.4.4:6881";
const PEER_BYTES: &[u8] = b"\x08\x08\x04\x04\x1a\xe1";
const STRAY_PEER_BYTES: &[u8] = b"\x01\x01\x01\x01\x1a\xe1";

/// How the tracker answers one datagram.
#[derive(Clone, Copy, Debug)]
pub enum Answer {
    Reply,
    Ignore,
    Error,
    /// A reply from another address first, then the reply.
    Foreign,
    /// A reply to another transaction first, then the reply.
    OtherTransaction,
    /// A reply a byte longer than any answer.
    Oversized,
}

pub struct UdpTracker {
    address: SocketAddr,
    script: Mutex<VecDeque<Answer>>,
    received: Mutex<Vec<Vec<u8>>>,
    inbox: Mutex<VecDeque<(Vec<u8>, SocketAddr)>>,
    arrived: Notify,
}

impl UdpTracker {
    pub fn new(address: SocketAddr, script: Vec<Answer>) -> Arc<Self> {
        Arc::new(Self {
            address,
            script: Mutex::new(script.into()),
            received: Mutex::default(),
            inbox: Mutex::default(),
            arrived: Notify::new(),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Every datagram received, in order.
    pub fn received(&self) -> Vec<Vec<u8>> {
        self.received.lock().expect("tracker lock").clone()
    }

    pub fn socket(self: Arc<Self>) -> Socket {
        Socket(self)
    }

    fn take(&self, datagram: &[u8]) {
        self.received
            .lock()
            .expect("tracker lock")
            .push(datagram.to_vec());
        let answer = self.script.lock().expect("tracker lock").pop_front();
        let mut inbox = self.inbox.lock().expect("tracker lock");
        for (reply, from) in replies(answer.unwrap_or(Answer::Reply), datagram, self.address) {
            inbox.push_back((reply, from));
        }
        self.arrived.notify_one();
    }
}

pub struct Socket(Arc<UdpTracker>);

#[async_trait]
impl TrackerSocket for Socket {
    async fn send(&self, datagram: &[u8]) -> io::Result<()> {
        self.0.take(datagram);
        Ok(())
    }

    async fn recv(&self, buffer: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        loop {
            let next = self.0.inbox.lock().expect("tracker lock").pop_front();
            if let Some((datagram, from)) = next {
                let length = datagram.len().min(buffer.len());
                buffer[..length].copy_from_slice(&datagram[..length]);
                return Ok((length, from));
            }
            self.0.arrived.notified().await;
        }
    }
}

fn replies(answer: Answer, datagram: &[u8], tracker: SocketAddr) -> Vec<(Vec<u8>, SocketAddr)> {
    let transaction: [u8; 4] = datagram[12..16].try_into().expect("a transaction");
    let is_connect = datagram[8..12] == 0_u32.to_be_bytes();
    let reply = |peer: &[u8], transaction: [u8; 4]| plain(is_connect, transaction, peer);
    let elsewhere = SocketAddr::new(tracker.ip(), tracker.port() + 1);
    let other = u32::from_be_bytes(transaction).wrapping_add(1).to_be_bytes();
    match answer {
        Answer::Reply => vec![(reply(PEER_BYTES, transaction), tracker)],
        Answer::Ignore => Vec::new(),
        Answer::Error => vec![(error(transaction), tracker)],
        Answer::Foreign => vec![
            (reply(STRAY_PEER_BYTES, transaction), elsewhere),
            (reply(PEER_BYTES, transaction), tracker),
        ],
        Answer::OtherTransaction => vec![
            (reply(STRAY_PEER_BYTES, other), tracker),
            (reply(PEER_BYTES, transaction), tracker),
        ],
        Answer::Oversized => {
            let mut long = reply(PEER_BYTES, transaction);
            long.resize(MAX_DATAGRAM_BYTES + 1, 0);
            vec![(long, tracker)]
        }
    }
}

fn plain(is_connect: bool, transaction: [u8; 4], peer: &[u8]) -> Vec<u8> {
    let action: u32 = if is_connect { 0 } else { 1 };
    let mut reply = action.to_be_bytes().to_vec();
    reply.extend_from_slice(&transaction);
    if is_connect {
        reply.extend_from_slice(&CONNECTION);
    } else {
        reply.extend_from_slice(b"\x00\x00\x07\x08\x00\x00\x00\x02\x00\x00\x00\x03");
        reply.extend_from_slice(peer);
    }
    reply
}

fn error(transaction: [u8; 4]) -> Vec<u8> {
    let mut reply = 3_u32.to_be_bytes().to_vec();
    reply.extend_from_slice(&transaction);
    reply.extend_from_slice(b"torrent not registered");
    reply
}
