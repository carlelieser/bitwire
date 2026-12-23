//! One announce to a UDP tracker (BEP 15): connect unless a connection id
//! from the last minute is kept, then announce, each sent again with a
//! longer wait when nothing comes back, all within one deadline.

use std::net::SocketAddr;
use std::time::Duration;

use bw_core::torrent::announce::{Announce, AnnounceReply, TrackerError, TrackerErrorKind, udp};
use url::{Host, Url};

use super::network::TrackerSocket;
use super::{TrackerClient, unreachable};

/// The whole announce, lookup included: every try's wait.
pub(super) fn deadline() -> Duration {
    (0..udp::MAX_TRIES).map(udp::timeout).sum()
}

#[derive(Clone, Copy)]
struct Attempt {
    transaction: u32,
    wait: Duration,
}

struct Exchange<'a> {
    client: &'a TrackerClient,
    socket: Box<dyn TrackerSocket>,
    tracker: SocketAddr,
}

pub(super) async fn announce(
    client: &TrackerClient,
    tracker: &Url,
    announce: &Announce,
) -> Result<AnnounceReply, TrackerError> {
    let exchange = Exchange::open(client, tracker).await?;
    let address = exchange.tracker;
    let options = udp::url_data(tracker);
    let mut tries = 0;
    while tries < udp::MAX_TRIES {
        let attempt = Attempt {
            transaction: transaction_id()?,
            wait: udp::timeout(tries),
        };
        let Some(id) = client.connection(address) else {
            if !exchange.connect(attempt).await? {
                tries += 1;
            }
            continue;
        };
        let mut request = udp::announce_request(id, attempt.transaction, announce).to_vec();
        request.extend_from_slice(&options);
        if let Some(answer) = exchange.ask(&request, attempt).await? {
            return udp::read_announce(&answer, attempt.transaction, address.is_ipv6());
        }
        tries += 1;
    }
    Err(unreachable("the tracker sent nothing in time"))
}

/// The tracker's first public address.
async fn address(client: &TrackerClient, tracker: &Url) -> Result<SocketAddr, TrackerError> {
    let unsupported = |message| TrackerError::new(TrackerErrorKind::Unsupported, message);
    let port = tracker
        .port()
        .ok_or_else(|| unsupported("a udp tracker needs a port"))?;
    let host = match tracker.host() {
        Some(Host::Ipv4(v4)) => v4.to_string(),
        Some(Host::Ipv6(v6)) => v6.to_string(),
        Some(Host::Domain(name)) => name.to_owned(),
        None => return Err(unsupported("a udp tracker needs a host")),
    };
    let found = client.guard.addresses(&host, port).await;
    let found = found.map_err(|reason| TrackerError::from(&reason))?;
    found
        .first()
        .copied()
        .ok_or_else(|| unreachable("the tracker has no address"))
}

impl<'a> Exchange<'a> {
    /// A socket for the tracker's first public address.
    async fn open(client: &'a TrackerClient, tracker: &Url) -> Result<Self, TrackerError> {
        let address = address(client, tracker).await?;
        let socket = client.guard.network().bind(address).await;
        let socket = socket.map_err(|_| unreachable("no socket for the tracker"))?;
        Ok(Self {
            client,
            socket,
            tracker: address,
        })
    }

    /// Asks for a connection id and keeps it; whether one came in time.
    async fn connect(&self, attempt: Attempt) -> Result<bool, TrackerError> {
        let request = udp::connect_request(attempt.transaction);
        let Some(answer) = self.ask(&request, attempt).await? else {
            return Ok(false);
        };
        let id = udp::read_connect(&answer, attempt.transaction)?;
        self.client.keep_connection(self.tracker, id);
        Ok(true)
    }

    /// Sends `request` and waits the attempt's time for its answer; `None`
    /// when it does not come.
    async fn ask(&self, request: &[u8], attempt: Attempt) -> Result<Option<Vec<u8>>, TrackerError> {
        let sent = self.socket.send(request).await;
        sent.map_err(|_| unreachable("the tracker could not be reached"))?;
        tokio::select! {
            biased;
            answer = self.answer(attempt.transaction) => answer.map(Some),
            () = self.client.clock.sleep(attempt.wait) => Ok(None),
        }
    }

    /// The first datagram from the tracker for `transaction`; others are
    /// passed over. One longer than any reply is kept a byte too long, for
    /// the reply's reader to refuse.
    async fn answer(&self, transaction: u32) -> Result<Vec<u8>, TrackerError> {
        let mut buffer = vec![0; udp::MAX_DATAGRAM_BYTES + 1];
        loop {
            let received = self.socket.recv(&mut buffer).await;
            let (length, from) = received.map_err(|_| unreachable("the tracker refused the datagram"))?;
            let datagram = &buffer[..length.min(buffer.len())];
            let is_for_us = datagram.get(4..8) == Some(&transaction.to_be_bytes()[..]);
            if from == self.tracker && is_for_us {
                return Ok(datagram.to_vec());
            }
        }
    }
}

fn transaction_id() -> Result<u32, TrackerError> {
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes)
        .map_err(|_| TrackerError::new(TrackerErrorKind::Unreachable, "no random source"))?;
    Ok(u32::from_ne_bytes(bytes))
}
