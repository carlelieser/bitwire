//! What the server records of the requests it gets and the connections it has open.

/// A request as the server received it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub method: String,
    pub version: http::Version,
    pub path: String,
    /// The query after `?`, as sent; `None` without one.
    pub query: Option<String>,
    pub range: Option<String>,
    pub if_range: Option<String>,
    /// Every request header as received, names in lower case.
    pub headers: Vec<(String, String)>,
    /// The connection it came over: 1 for the first the server accepted.
    pub connection: u64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ConnectionId(pub(super) u64);

impl Recorded {
    /// The value of the request header `name`, matched without regard to case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// What the server has had open, now and at most at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Connections {
    pub accepted: u64,
    pub open: u64,
    pub peak_open: u64,
    /// Responses still sending; over HTTP/2 several share one connection.
    pub in_flight: u64,
    pub peak_in_flight: u64,
    /// Responses waiting on the rate cap's clock before their next frame.
    pub pacing: u64,
    /// Body bytes of every response, handed to their connections so far.
    pub body_bytes: u64,
}

/// What the server sent for one path: its body bytes, and when each
/// request for it came, since the server started on its clock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceCount {
    pub bytes: u64,
    pub attempts: Vec<std::time::Duration>,
}
