//! UDP trackers (BEP 15): the connect and announce datagrams, the replies
//! read against the transaction that asked, and how long to wait for each.

use std::time::Duration;

use url::Url;

use super::http::{compact_v4, compact_v6};
use super::{
    Announce, AnnounceEvent, AnnounceReply, MAX_PEERS_PER_REPLY, TrackerError, TrackerErrorKind, asked,
    interval, keep_peers, message,
};

const PROTOCOL_ID: u64 = 0x0417_2710_1980;
const CONNECT: u32 = 0;
const ANNOUNCE: u32 = 1;
const ERROR: u32 = 3;
const END_OF_OPTIONS: u8 = 0x0;
const URL_DATA: u8 = 0x2;
const ANNOUNCE_HEAD_BYTES: usize = 20;
const V6_PEER_BYTES: usize = 18;

/// Tries of one request before the tracker counts as unreachable; BEP 15
/// allows nine, which would hold an announce for over an hour.
pub const MAX_TRIES: u32 = 4;

/// How long a connection id may be used after the tracker gave it.
pub const CONNECTION_LIFETIME: Duration = Duration::from_secs(60);

/// The largest reply read: the most peers asked for, over IPv6. A longer
/// datagram is refused, not cut.
pub const MAX_DATAGRAM_BYTES: usize = ANNOUNCE_HEAD_BYTES + MAX_PEERS_PER_REPLY * V6_PEER_BYTES;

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
    at.put(
        &i32::try_from(asked(announce.wanted))
            .unwrap_or(i32::MAX)
            .to_be_bytes(),
    );
    at.put(&announce.port.to_be_bytes());
    datagram
}

/// The options (BEP 41) that follow an announce datagram: the tracker
/// URL's path and query as URL data in parts of at most 255 bytes, so a
/// passkey in them reaches the tracker as over HTTP; none for a bare `/`.
pub fn url_data(tracker: &Url) -> Vec<u8> {
    let path = match tracker.query() {
        Some(query) => format!("{}?{query}", tracker.path()),
        None => tracker.path().to_owned(),
    };
    if matches!(path.as_str(), "" | "/") {
        return Vec::new();
    }
    let mut options = Vec::with_capacity(path.len() + path.len() / 255 * 2 + 3);
    for part in path.as_bytes().chunks(255) {
        options.push(URL_DATA);
        options.push(u8::try_from(part.len()).unwrap_or(u8::MAX));
        options.extend_from_slice(part);
    }
    options.push(END_OF_OPTIONS);
    options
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
    if datagram.len() > MAX_DATAGRAM_BYTES {
        return Err(TrackerError::malformed("the reply is larger than any answer"));
    }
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
