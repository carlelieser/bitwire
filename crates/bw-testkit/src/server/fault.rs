use std::time::Duration;

/// One way to misbehave on one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Close the connection after sending this many body bytes.
    DropAfter(u64),
    /// Send this many body bytes, pause, then send the rest.
    StallAfter { bytes: u64, pause: Duration },
    /// Serve the range shifted forward by this many bytes; `Content-Range`
    /// reports what was actually sent.
    WrongRange { shift: u64 },
    /// Change the resource's ETag before responding; it stays changed.
    ChangeEtag(String),
    /// Answer `429 Too Many Requests` with `Retry-After` in seconds.
    TooManyRequests { retry_after: Duration },
    /// Flip every bit of the byte at this offset of the resource.
    CorruptByte { offset: u64 },
    /// Ignore `Range` and answer `200` with the whole body.
    IgnoreRange,
    /// Answer with this status and an empty body.
    Status(u16),
}
