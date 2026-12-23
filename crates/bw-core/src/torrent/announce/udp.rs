//! UDP trackers (BEP 15): the connect and announce datagrams, the replies
//! read against the transaction that asked, and how long to wait for each.

use std::time::Duration;

use super::http::{compact_v4, compact_v6};
use super::{
    Announce, AnnounceEvent, AnnounceReply, TrackerError, TrackerErrorKind, interval, keep_peers, message,
};

const PROTOCOL_ID: u64 = 0x0417_2710_1980;
const CONNECT: u32 = 0;
const ANNOUNCE: u32 = 1;
const ERROR: u32 = 3;

/// Tries of one request before the tracker counts as unreachable; BEP 15
/// allows nine, which would hold an announce for over an hour.
pub const MAX_TRIES: u32 = 4;

/// How long a connection id may be used after the tracker gave it.
pub const CONNECTION_LIFETIME: Duration = Duration::from_secs(60);

/// The largest datagram read: a reply of the most peers kept, over IPv6.
pub const MAX_DATAGRAM_BYTES: usize = 4096;

/// How long to wait for the answer to try `n`, counted from 0: 15 s,
/// doubling each time (BEP 15).
pub fn timeout(n: u32) -> Duration {
    Duration::from_secs(15 << n.min(MAX_TRIES))
}

pub fn connect_request(transaction: u32) -> [u8; 16] {
    let mut datagram = [0; 16];
    datagram[..8].copy_from_slice(&PROTOCOL_ID.to_be_bytes());
    datagram[8..12].copy_from_slice(&CONNECT.to_be_bytes());
    datagram[12..].copy_from_slice(&transaction.to_be_bytes());
    datagram
}

/// The connection id in the answer to the connect of `transaction`.
pub fn read_connect(datagram: &[u8], transaction: u32) -> Result<u64, TrackerError> {
    let body = answer(datagram, CONNECT, transaction)?;
    let id = body
        .get(..8)
        .ok_or_else(|| TrackerError::malformed("the connect reply is short"))?;
    Ok(u64::from_be_bytes(id.try_into().unwrap_or_default()))
}

pub fn announce_request(connection: u64, transaction: u32, announce: &Announce) -> [u8; 98] {
    let mut datagram = [0; 98];
    let mut at = Writer(&mut datagram, 0);
    at.put(&connection.to_be_bytes());
    at.put(&ANNOUNCE.to_be_bytes());
    at.put(&transaction.to_be_bytes());
    at.put(&announce.info_hash);
    at.put(&announce.peer_id);
    at.put(&announce.downloaded.to_be_bytes());
    at.put(&announce.left.to_be_bytes());
    at.put(&announce.uploaded.to_be_bytes());
    at.put(&event_code(announce.event).to_be_bytes());
    // No address of our own: the tracker uses the one it sees.
    at.put(&0_u32.to_be_bytes());
    at.put(&announce.key.to_be_bytes());
    at.put(&i32::try_from(announce.wanted).unwrap_or(i32::MAX).to_be_bytes());
    at.put(&announce.port.to_be_bytes());
    datagram
}

struct Writer<'a>(&'a mut [u8], usize);

impl Writer<'_> {
    fn put(&mut self, bytes: &[u8]) {
        self.0[self.1..self.1 + bytes.len()].copy_from_slice(bytes);
        self.1 += bytes.len();
    }
}

fn event_code(event: AnnounceEvent) -> u32 {
    match event {
        AnnounceEvent::Regular => 0,
        AnnounceEvent::Completed => 1,
        AnnounceEvent::Started => 2,
        AnnounceEvent::Stopped => 3,
    }
}

/// The reply to the announce of `transaction`; peers are six bytes each
/// from a tracker reached over IPv4, eighteen over IPv6.
pub fn read_announce(datagram: &[u8], transaction: u32, is_v6: bool) -> Result<AnnounceReply, TrackerError> {
    let body = answer(datagram, ANNOUNCE, transaction)?;
    let (head, peers) = body
        .split_at_checked(12)
        .ok_or_else(|| TrackerError::malformed("the announce reply is short"))?;
    let word = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let found: Vec<_> = if is_v6 {
        compact_v6(peers).collect()
    } else {
        compact_v4(peers).collect()
    };
    Ok(AnnounceReply {
        interval: interval(u64::from(word(0))),
        min_interval: None,
        peers: keep_peers(found),
        leechers: Some(word(4)),
        seeders: Some(word(8)),
        tracker_id: None,
        warning: None,
    })
}

/// What follows the action and transaction of an answer to `action`; an
/// error answer is the tracker's refusal.
fn answer(datagram: &[u8], action: u32, transaction: u32) -> Result<&[u8], TrackerError> {
    let (head, body) = datagram
        .split_at_checked(8)
        .ok_or_else(|| TrackerError::malformed("the reply is short"))?;
    let answered = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
    let echoed = u32::from_be_bytes([head[4], head[5], head[6], head[7]]);
    if echoed != transaction {
        return Err(TrackerError::malformed("the reply is for another request"));
    }
    if answered == ERROR {
        return Err(TrackerError::new(TrackerErrorKind::Refused, message(body)));
    }
    if answered != action {
        return Err(TrackerError::malformed("the reply answers another action"));
    }
    Ok(body)
}
