#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub method: String,
    pub version: http::Version,
    pub path: String,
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
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Connections {
    pub accepted: u64,
    pub open: u64,
    pub peak_open: u64,
    /// Responses still sending; over HTTP/2 several share one connection.
    pub in_flight: u64,
    pub peak_in_flight: u64,
    pub pacing: u64,
    pub body_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceCount {
    pub bytes: u64,
    pub attempts: Vec<std::time::Duration>,
}
