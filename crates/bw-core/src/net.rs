//! Ports the engine refuses to reach (ARCHITECTURE §12.3, A-3): a tracker
//! or a peer a stranger named could otherwise aim a request at another
//! service, such as SMTP, IRC, or NFS, and `proxy.manual.port` may not be
//! one either (A-105). Which addresses are refused is
//! `crate::special_addresses`.

/// The Fetch standard's "bad port" list (Fetch, "Port blocking"), as of
/// its revision of 21 December 2026. Downloads the person adds are not
/// checked against it.
pub const BLOCKED_PORTS: [u16; 83] = [
    0, 1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101, 102, 103,
    104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427, 465, 512, 513, 514,
    515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990, 993, 995, 1719, 1720, 1723,
    2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668, 6669, 6679, 6697, 10080,
];

/// Whether `port` is on [`BLOCKED_PORTS`].
pub fn is_blocked_port(port: u16) -> bool {
    BLOCKED_PORTS.binary_search(&port).is_ok()
}
