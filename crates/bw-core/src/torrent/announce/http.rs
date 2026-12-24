//! HTTP trackers (BEP 3, BEP 23, BEP 7): the announce URL, and the
//! bencoded reply read within bounds.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use url::Url;

use super::{
    Announce, AnnounceEvent, AnnounceReply, MAX_REPLY_BYTES, MAX_TRACKER_ID_BYTES, TrackerError,
    TrackerErrorKind, asked, interval, keep_peers, message,
};
use crate::torrent::bencode::{self, DecodeLimits, Dict, Value};

/// Everything but RFC 3986's unreserved characters is escaped.
const QUERY: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// A reply of [`MAX_REPLY_BYTES`] holds no more values than this.
const REPLY: DecodeLimits = DecodeLimits {
    max_depth: 4,
    max_values: MAX_REPLY_BYTES / 2,
};

/// `tracker` with the announce's parameters after any query it has, so a
/// private tracker's passkey stays where the torrent put it.
pub fn announce_url(tracker: &Url, announce: &Announce) -> Url {
    let mut query = tracker.query().map(str::to_owned).unwrap_or_default();
    if !query.is_empty() {
        query.push('&');
    }
    query.push_str(&parameters(announce));
    let mut url = tracker.clone();
    url.set_query(Some(&query));
    url.set_fragment(None);
    url
}

fn parameters(announce: &Announce) -> String {
    let mut pairs = vec![
        ("info_hash", bytes(&announce.info_hash)),
        ("peer_id", bytes(&announce.peer_id)),
        ("port", announce.port.to_string()),
        ("uploaded", announce.uploaded.to_string()),
        ("downloaded", announce.downloaded.to_string()),
        ("left", announce.left.to_string()),
        ("compact", "1".to_owned()),
        ("no_peer_id", "1".to_owned()),
        ("numwant", asked(announce.wanted).to_string()),
        ("key", format!("{:08x}", announce.key)),
    ];
    if let Some(event) = event_name(announce.event) {
        pairs.push(("event", event.to_owned()));
    }
    if let Some(id) = &announce.tracker_id {
        pairs.push(("trackerid", utf8_percent_encode(id, QUERY).to_string()));
    }
    let joined: Vec<String> = pairs
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    joined.join("&")
}

fn bytes(raw: &[u8]) -> String {
    percent_encoding::percent_encode(raw, QUERY).to_string()
}

fn event_name(event: AnnounceEvent) -> Option<&'static str> {
    match event {
        AnnounceEvent::Regular => None,
        AnnounceEvent::Started => Some("started"),
        AnnounceEvent::Completed => Some("completed"),
        AnnounceEvent::Stopped => Some("stopped"),
    }
}

/// The reply in `body`, or why there is none to use.
pub fn read_reply(body: &[u8]) -> Result<AnnounceReply, TrackerError> {
    if body.len() > MAX_REPLY_BYTES {
        return Err(TrackerError::malformed("the reply is too large"));
    }
    let value = bencode::decode(body, REPLY).map_err(|error| TrackerError::malformed(error.to_string()))?;
    let Value::Dict(reply) = value else {
        return Err(TrackerError::malformed("the reply is not a dictionary"));
    };
    if let Some(reason) = reply.bytes("failure reason") {
        return Err(TrackerError::new(TrackerErrorKind::Refused, message(reason)));
    }
    let interval = seconds(&reply, "interval")?.ok_or_else(|| TrackerError::malformed("no interval"))?;
    let min_interval = seconds(&reply, "min interval")?;
    Ok(AnnounceReply {
        interval: interval.max(min_interval.unwrap_or_default()),
        min_interval,
        peers: keep_peers(peers(&reply)),
        seeders: count(&reply, "complete"),
        leechers: count(&reply, "incomplete"),
        tracker_id: reply.bytes("tracker id").and_then(tracker_id),
        warning: reply.bytes("warning message").map(message),
    })
}

fn seconds(reply: &Dict<'_>, key: &str) -> Result<Option<Duration>, TrackerError> {
    let Some(value) = reply.integer(key) else {
        return Ok(None);
    };
    let seconds =
        u64::try_from(value).map_err(|_| TrackerError::malformed(format!("{key} is out of range")))?;
    Ok(Some(interval(seconds)))
}

fn count(reply: &Dict<'_>, key: &str) -> Option<u32> {
    reply.integer(key).and_then(|value| u32::try_from(value).ok())
}

/// Sent back only as the tracker gave it: printable ASCII, and short.
fn tracker_id(raw: &[u8]) -> Option<String> {
    let is_plain = raw.len() <= MAX_TRACKER_ID_BYTES && raw.iter().all(u8::is_ascii_graphic);
    is_plain.then(|| String::from_utf8_lossy(raw).into_owned())
}

/// Compact IPv4 peers or a list of peer dictionaries under `peers`, and
/// compact IPv6 peers under `peers6`.
fn peers<'a>(reply: &'a Dict<'a>) -> impl Iterator<Item = SocketAddr> + 'a {
    let compact = reply.bytes("peers").into_iter().flat_map(compact_v4);
    let listed = reply.list("peers").into_iter().flatten().filter_map(listed_peer);
    let v6 = reply.bytes("peers6").into_iter().flat_map(compact_v6);
    compact.chain(listed).chain(v6)
}

/// Six bytes a peer: an IPv4 address and a port, big-endian.
pub(crate) fn compact_v4(raw: &[u8]) -> impl Iterator<Item = SocketAddr> + '_ {
    raw.chunks_exact(6).map(|chunk| {
        let address = Ipv4Addr::new(chunk[0], chunk[1], chunk[2], chunk[3]);
        SocketAddr::new(IpAddr::V4(address), u16::from_be_bytes([chunk[4], chunk[5]]))
    })
}

/// Eighteen bytes a peer: an IPv6 address and a port, big-endian.
pub(crate) fn compact_v6(raw: &[u8]) -> impl Iterator<Item = SocketAddr> + '_ {
    raw.chunks_exact(18).map(|chunk| {
        let mut octets = [0; 16];
        octets.copy_from_slice(&chunk[..16]);
        let port = u16::from_be_bytes([chunk[16], chunk[17]]);
        SocketAddr::new(IpAddr::V6(Ipv6Addr::from(octets)), port)
    })
}

/// A peer dictionary whose `ip` is an address (a host name is skipped).
fn listed_peer(value: &Value<'_>) -> Option<SocketAddr> {
    let Value::Dict(peer) = value else {
        return None;
    };
    let address: IpAddr = std::str::from_utf8(peer.bytes("ip")?).ok()?.parse().ok()?;
    let port = u16::try_from(peer.integer("port")?).ok()?;
    Some(SocketAddr::new(address, port))
}
