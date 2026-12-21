use http::StatusCode;

/// A redirect the server answers a path with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redirect {
    pub status: StatusCode,
    /// The `Location` header exactly as sent: absolute, or relative to the
    /// request URL.
    pub location: String,
}

impl Redirect {
    /// A redirect with a 3xx `status`; panics on any other, since a test
    /// that asks for one has a typo.
    pub fn new(status: u16, location: impl Into<String>) -> Self {
        let status = StatusCode::from_u16(status).expect("a valid status");
        assert!(status.is_redirection(), "{status} is not a redirect status");
        Self {
            status,
            location: location.into(),
        }
    }
}
