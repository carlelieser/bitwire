//! Addresses that are not globally reachable (ARCHITECTURE §12.3, A-79):
//! one table, read by the torrent session's peer filter and by the tracker
//! address check, so neither keeps its own list.

mod prefix;
mod spans;
mod table;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub use prefix::{AddressRange, Prefix};
pub use table::{
    ALSO_REFUSED, EMBEDDING_IPV4, GLOBALLY_REACHABLE_INSIDE, NOT_GLOBALLY_REACHABLE, SpecialBlock,
};

use prefix::like;
use spans::Span;

/// Whether `address` is a unicast address on the public internet: outside
/// every refused block, or inside a globally reachable block within one.
/// An IPv4 address embedded in IPv6 ([`EMBEDDING_IPV4`]) is judged as IPv4.
pub fn is_globally_reachable(address: IpAddr) -> bool {
    let judged = judged_as(address);
    let is_refused = refused_blocks().any(|block| block.prefix.contains(judged));
    let is_reachable_inside = GLOBALLY_REACHABLE_INSIDE
        .iter()
        .any(|block| block.prefix.contains(judged));
    !is_refused || is_reachable_inside
}

/// Every address [`is_globally_reachable`] refuses, as sorted, disjoint,
/// inclusive ranges: IPv4 first, then IPv6 with the embedded forms of the
/// refused IPv4 ranges. Touching ranges are joined, so the address beside
/// each range is reachable.
pub fn refused_ranges() -> Vec<AddressRange> {
    let ipv4 = refused_spans(true);
    let mut ipv6 = refused_spans(false);
    for block in EMBEDDING_IPV4 {
        let base = block.prefix.first_bits();
        ipv6.extend(ipv4.iter().map(|span| Span {
            first: base | span.first,
            last: base | span.last,
        }));
    }
    let ipv6 = spans::merged(ipv6);
    let ipv4_ranges = ipv4
        .iter()
        .map(|span| range_of(IpAddr::V4(Ipv4Addr::UNSPECIFIED), span));
    let ipv6_ranges = ipv6
        .iter()
        .map(|span| range_of(IpAddr::V6(Ipv6Addr::UNSPECIFIED), span));
    ipv4_ranges.chain(ipv6_ranges).collect()
}

fn judged_as(address: IpAddr) -> IpAddr {
    let IpAddr::V6(ipv6) = address else {
        return address;
    };
    let is_embedding = EMBEDDING_IPV4.iter().any(|block| block.prefix.contains(address));
    if is_embedding {
        IpAddr::V4(Ipv4Addr::from_bits(ipv6.to_bits() as u32))
    } else {
        address
    }
}

fn refused_blocks() -> impl Iterator<Item = &'static SpecialBlock> {
    NOT_GLOBALLY_REACHABLE.iter().chain(ALSO_REFUSED)
}

fn refused_spans(is_ipv4: bool) -> Vec<Span> {
    let of_family = |block: &&SpecialBlock| block.prefix.network().is_ipv4() == is_ipv4;
    let refused = refused_blocks().filter(of_family).map(span_of).collect();
    let holes = GLOBALLY_REACHABLE_INSIDE
        .iter()
        .filter(of_family)
        .map(span_of)
        .collect();
    spans::without(spans::merged(refused), &spans::merged(holes))
}

fn span_of(block: &SpecialBlock) -> Span {
    Span {
        first: block.prefix.first_bits(),
        last: block.prefix.last_bits(),
    }
}

fn range_of(family: IpAddr, span: &Span) -> AddressRange {
    AddressRange {
        first: like(family, span.first),
        last: like(family, span.last),
    }
}
