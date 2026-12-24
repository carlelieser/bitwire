//! The rows of IANA's IPv4 Special-Purpose Address Registry (updated
//! 2026-12-08) and IPv6 Special-Purpose Address Registry (updated
//! 2025-10-09), as published at
//! <https://www.iana.org/assignments/iana-ipv4-special-registry> and
//! <https://www.iana.org/assignments/iana-ipv6-special-registry>. Each row
//! keeps the registry's name and RFC column. Recheck at each release
//! (RELEASING.md).

use super::prefix::{Prefix, v4, v6};

/// One registry row: its address block, name, and RFC column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpecialBlock {
    pub prefix: Prefix,
    pub name: &'static str,
    pub reference: &'static str,
}

const fn block(prefix: Prefix, name: &'static str, reference: &'static str) -> SpecialBlock {
    SpecialBlock {
        prefix,
        name,
        reference,
    }
}

/// Every row whose Globally Reachable is False, except `::ffff:0:0/96`,
/// which is in [`EMBEDDING_IPV4`].
pub const NOT_GLOBALLY_REACHABLE: &[SpecialBlock] = &[
    block(v4([0, 0, 0, 0], 8), "\"This network\"", "RFC 791, Section 3.2"),
    block(
        v4([0, 0, 0, 0], 32),
        "\"This host on this network\"",
        "RFC 1122, Section 3.2.1.3",
    ),
    block(v4([10, 0, 0, 0], 8), "Private-Use", "RFC 1918"),
    block(v4([100, 64, 0, 0], 10), "Shared Address Space", "RFC 6598"),
    block(v4([127, 0, 0, 0], 8), "Loopback", "RFC 1122, Section 3.2.1.3"),
    block(v4([169, 254, 0, 0], 16), "Link Local", "RFC 3927"),
    block(v4([172, 16, 0, 0], 12), "Private-Use", "RFC 1918"),
    block(
        v4([192, 0, 0, 0], 24),
        "IETF Protocol Assignments",
        "RFC 6890, Section 2.1",
    ),
    block(
        v4([192, 0, 0, 0], 29),
        "IPv4 Service Continuity Prefix",
        "RFC 7335",
    ),
    block(
        v4([192, 0, 0, 8], 32),
        "IPv4 dummy address",
        "RFC 7600; RFC-ietf-intarea-v4-via-v6-12",
    ),
    block(
        v4([192, 0, 0, 170], 32),
        "NAT64/DNS64 Discovery",
        "RFC 8880; RFC 7050, Section 2.2",
    ),
    block(
        v4([192, 0, 0, 171], 32),
        "NAT64/DNS64 Discovery",
        "RFC 8880; RFC 7050, Section 2.2",
    ),
    block(v4([192, 0, 2, 0], 24), "Documentation (TEST-NET-1)", "RFC 5737"),
    block(v4([192, 88, 99, 2], 32), "6a44-relay anycast address", "RFC 6751"),
    block(v4([192, 168, 0, 0], 16), "Private-Use", "RFC 1918"),
    block(v4([198, 18, 0, 0], 15), "Benchmarking", "RFC 2544"),
    block(
        v4([198, 51, 100, 0], 24),
        "Documentation (TEST-NET-2)",
        "RFC 5737",
    ),
    block(v4([203, 0, 113, 0], 24), "Documentation (TEST-NET-3)", "RFC 5737"),
    block(v4([240, 0, 0, 0], 4), "Reserved", "RFC 1112, Section 4"),
    block(
        v4([255, 255, 255, 255], 32),
        "Limited Broadcast",
        "RFC 8190; RFC 919, Section 7",
    ),
    block(v6([0, 0, 0, 0, 0, 0, 0, 1], 128), "Loopback Address", "RFC 4291"),
    block(
        v6([0, 0, 0, 0, 0, 0, 0, 0], 128),
        "Unspecified Address",
        "RFC 4291",
    ),
    block(
        v6([0x64, 0xff9b, 1, 0, 0, 0, 0, 0], 48),
        "IPv4-IPv6 Translat.",
        "RFC 8215",
    ),
    block(
        v6([0x100, 0, 0, 0, 0, 0, 0, 0], 64),
        "Discard-Only Address Block",
        "RFC 6666",
    ),
    block(
        v6([0x100, 0, 0, 1, 0, 0, 0, 0], 64),
        "Dummy IPv6 Prefix",
        "RFC 9780",
    ),
    block(
        v6([0x2001, 0, 0, 0, 0, 0, 0, 0], 23),
        "IETF Protocol Assignments",
        "RFC 2928",
    ),
    block(
        v6([0x2001, 2, 0, 0, 0, 0, 0, 0], 48),
        "Benchmarking",
        "RFC 5180; RFC Errata 1752",
    ),
    block(
        v6([0x2001, 0xdb8, 0, 0, 0, 0, 0, 0], 32),
        "Documentation",
        "RFC 3849",
    ),
    block(v6([0x3fff, 0, 0, 0, 0, 0, 0, 0], 20), "Documentation", "RFC 9637"),
    block(
        v6([0x5f00, 0, 0, 0, 0, 0, 0, 0], 16),
        "Segment Routing (SRv6) SIDs",
        "RFC 9602",
    ),
    block(
        v6([0xfc00, 0, 0, 0, 0, 0, 0, 0], 7),
        "Unique-Local",
        "RFC 4193; RFC 8190",
    ),
    block(
        v6([0xfe80, 0, 0, 0, 0, 0, 0, 0], 10),
        "Link-Local Unicast",
        "RFC 4291",
    ),
];

/// The rows whose Globally Reachable is True inside a row above
/// (192.0.0.0/24's footnote 2, 2001::/23's footnote 1).
pub const GLOBALLY_REACHABLE_INSIDE: &[SpecialBlock] = &[
    block(
        v4([192, 0, 0, 9], 32),
        "Port Control Protocol Anycast",
        "RFC 7723",
    ),
    block(
        v4([192, 0, 0, 10], 32),
        "Traversal Using Relays around NAT Anycast",
        "RFC 8155",
    ),
    block(
        v6([0x2001, 1, 0, 0, 0, 0, 0, 1], 128),
        "Port Control Protocol Anycast",
        "RFC 7723",
    ),
    block(
        v6([0x2001, 1, 0, 0, 0, 0, 0, 2], 128),
        "Traversal Using Relays around NAT Anycast",
        "RFC 8155",
    ),
    block(
        v6([0x2001, 1, 0, 0, 0, 0, 0, 3], 128),
        "DNS-SD Service Registration Protocol Anycast",
        "RFC 9665",
    ),
    block(v6([0x2001, 3, 0, 0, 0, 0, 0, 0], 32), "AMT", "RFC 7450"),
    block(v6([0x2001, 4, 0x112, 0, 0, 0, 0, 0], 48), "AS112-v6", "RFC 7535"),
    block(v6([0x2001, 0x20, 0, 0, 0, 0, 0, 0], 28), "ORCHIDv2", "RFC 7343"),
    block(
        v6([0x2001, 0x30, 0, 0, 0, 0, 0, 0], 28),
        "Drone Remote ID Protocol Entity Tags (DETs) Prefix",
        "RFC 9374",
    ),
];

/// IPv6 blocks whose last 32 bits are an IPv4 address, judged as that
/// address (A-79). The IPv4-mapped row is Globally Reachable False in the
/// registry; the NAT64 well-known prefix is True.
pub const EMBEDDING_IPV4: &[SpecialBlock] = &[
    block(
        v6([0, 0, 0, 0, 0, 0xffff, 0, 0], 96),
        "IPv4-mapped Address",
        "RFC 4291",
    ),
    block(
        v6([0x64, 0xff9b, 0, 0, 0, 0, 0, 0], 96),
        "IPv4-IPv6 Translat.",
        "RFC 6052",
    ),
];

/// Refused though not Globally Reachable False in the special-purpose
/// registries: 6to4, IPv4-compatible and site-local addresses are
/// deprecated (RFC 7526, RFC 4291, RFC 3879; A-79), and multicast is never
/// a peer or tracker (A-6).
pub const ALSO_REFUSED: &[SpecialBlock] = &[
    block(
        v6([0x2002, 0, 0, 0, 0, 0, 0, 0], 16),
        "6to4",
        "RFC 3056; RFC 7526",
    ),
    block(
        v6([0, 0, 0, 0, 0, 0, 0, 0], 96),
        "IPv4-Compatible IPv6 Address",
        "RFC 4291, Section 2.5.5.1",
    ),
    block(
        v6([0xfec0, 0, 0, 0, 0, 0, 0, 0], 10),
        "Site-Local Unicast",
        "RFC 3879",
    ),
    block(v4([224, 0, 0, 0], 4), "Multicast", "RFC 5771"),
    block(
        v6([0xff00, 0, 0, 0, 0, 0, 0, 0], 8),
        "Multicast",
        "RFC 4291, Section 2.7",
    ),
];
