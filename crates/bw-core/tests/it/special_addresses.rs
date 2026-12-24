//! The table of addresses that are not globally reachable (A-79), against
//! IANA's special-purpose registries as of the table's stated dates.

use std::net::IpAddr;

use bw_core::special_addresses::{
    ALSO_REFUSED, AddressRange, EMBEDDING_IPV4, GLOBALLY_REACHABLE_INSIDE, NOT_GLOBALLY_REACHABLE,
    SpecialBlock, is_globally_reachable, refused_ranges,
};

/// Every registry row whose Globally Reachable is False, copied from the
/// published CSV files (IPv4 2026-12-08, IPv6 2025-10-09).
const REGISTRY_NOT_GLOBALLY_REACHABLE: &[&str] = &[
    "0.0.0.0/8",
    "0.0.0.0/32",
    "10.0.0.0/8",
    "100.64.0.0/10",
    "127.0.0.0/8",
    "169.254.0.0/16",
    "172.16.0.0/12",
    "192.0.0.0/24",
    "192.0.0.0/29",
    "192.0.0.8/32",
    "192.0.0.170/32",
    "192.0.0.171/32",
    "192.0.2.0/24",
    "192.88.99.2/32",
    "192.168.0.0/16",
    "198.18.0.0/15",
    "198.51.100.0/24",
    "203.0.113.0/24",
    "240.0.0.0/4",
    "255.255.255.255/32",
    "::1/128",
    "::/128",
    "::ffff:0:0/96",
    "64:ff9b:1::/48",
    "100::/64",
    "100:0:0:1::/64",
    "2001::/23",
    "2001:2::/48",
    "2001:db8::/32",
    "3fff::/20",
    "5f00::/16",
    "fc00::/7",
    "fe80::/10",
];

fn parsed(block: &str) -> (IpAddr, u8) {
    let (network, prefix_len) = block.split_once('/').expect("a block has a prefix length");
    let network = network.parse().expect("a block's network is an address");
    (network, prefix_len.parse().expect("a prefix length is a number"))
}

fn ends(block: &str) -> [IpAddr; 2] {
    let (network, prefix_len) = parsed(block);
    let width = if network.is_ipv4() { 32 } else { 128 };
    let host_mask = u128::MAX
        .checked_shr(128 - (width - u32::from(prefix_len)))
        .unwrap_or(0);
    let first = bits(network) & !host_mask;
    [like(network, first), like(network, first | host_mask)]
}

fn bits(address: IpAddr) -> u128 {
    match address {
        IpAddr::V4(address) => u128::from(address.to_bits()),
        IpAddr::V6(address) => address.to_bits(),
    }
}

fn like(family: IpAddr, value: u128) -> IpAddr {
    match family {
        IpAddr::V4(_) => IpAddr::V4(u32::try_from(value).expect("an IPv4 value").into()),
        IpAddr::V6(_) => IpAddr::V6(value.into()),
    }
}

fn address(text: &str) -> IpAddr {
    text.parse().expect("a valid address")
}

fn key(block: &SpecialBlock) -> (IpAddr, u8) {
    (block.prefix.network(), block.prefix.prefix_len())
}

fn is_exported(address: IpAddr, ranges: &[AddressRange]) -> bool {
    ranges.iter().any(|range| {
        let is_same_family = range.first.is_ipv4() == address.is_ipv4();
        is_same_family && bits(range.first) <= bits(address) && bits(address) <= bits(range.last)
    })
}

fn assert_refused(address: IpAddr, ranges: &[AddressRange]) {
    assert!(!is_globally_reachable(address), "{address} is refused");
    assert!(is_exported(address, ranges), "{address} is in an exported range");
}

fn assert_allowed(address: IpAddr, ranges: &[AddressRange]) {
    assert!(is_globally_reachable(address), "{address} is allowed");
    assert!(!is_exported(address, ranges), "{address} is in no exported range");
}

/// The address just after or just before `address` in its own family.
fn beside(address: IpAddr, is_after: bool) -> Option<IpAddr> {
    let value = bits(address);
    let next = if is_after {
        value.checked_add(1)
    } else {
        value.checked_sub(1)
    }?;
    let is_ipv4_overflow = address.is_ipv4() && next > u128::from(u32::MAX);
    (!is_ipv4_overflow).then(|| like(address, next))
}

#[test]
fn the_table_holds_every_registry_block_that_is_not_globally_reachable() {
    let table: Vec<_> = NOT_GLOBALLY_REACHABLE
        .iter()
        .chain(EMBEDDING_IPV4)
        .map(key)
        .collect();
    let registry: Vec<_> = REGISTRY_NOT_GLOBALLY_REACHABLE
        .iter()
        .map(|block| parsed(block))
        .collect();

    for block in &registry {
        assert!(table.contains(block), "{block:?} is in the table");
    }
    for row in NOT_GLOBALLY_REACHABLE {
        assert!(registry.contains(&key(row)), "{} is in the registry", row.prefix);
    }
}

#[test]
fn every_registry_block_is_refused_at_both_ends() {
    let ranges = refused_ranges();

    for block in REGISTRY_NOT_GLOBALLY_REACHABLE {
        for end in ends(block) {
            assert_refused(end, &ranges);
        }
    }
}

#[test]
fn every_row_refused_beyond_the_registry_is_refused_whole() {
    let ranges = refused_ranges();

    for row in ALSO_REFUSED {
        let range = row.prefix.range();
        assert_refused(range.first, &ranges);
        assert_refused(range.last, &ranges);
    }
    assert_refused(address("2002:808:808::1"), &ranges);
}

#[test]
fn mapped_and_nat64_forms_of_a_private_address_are_refused() {
    let ranges = refused_ranges();

    assert_refused(address("::ffff:10.0.0.1"), &ranges);
    assert_refused(address("64:ff9b::10.0.0.1"), &ranges);
    assert_allowed(address("::ffff:8.8.8.8"), &ranges);
    assert_allowed(address("64:ff9b::8.8.8.8"), &ranges);
}

#[test]
fn globally_reachable_blocks_inside_refused_ones_are_allowed() {
    let ranges = refused_ranges();

    for row in GLOBALLY_REACHABLE_INSIDE {
        let range = row.prefix.range();
        assert_allowed(range.first, &ranges);
        assert_allowed(range.last, &ranges);
    }
    assert_refused(address("2001::1"), &ranges);
}

#[test]
fn the_exported_ranges_are_refused_and_the_addresses_beside_them_allowed() {
    let ranges = refused_ranges();

    for range in &ranges {
        assert_refused(range.first, &ranges);
        assert_refused(range.last, &ranges);
        for beside in [beside(range.first, false), beside(range.last, true)]
            .into_iter()
            .flatten()
        {
            assert_allowed(beside, &ranges);
        }
    }
}

#[test]
fn the_exported_ranges_are_sorted_and_disjoint_within_each_family() {
    let ranges = refused_ranges();

    for pair in ranges.windows(2) {
        let (before, after) = (&pair[0], &pair[1]);
        let is_same_family = before.last.is_ipv4() == after.first.is_ipv4();
        assert!(
            !is_same_family || bits(before.last) < bits(after.first),
            "{before:?} precedes {after:?}"
        );
    }
    assert!(
        ranges.first().is_some_and(|range| range.first.is_ipv4()),
        "IPv4 comes first"
    );
    assert!(
        ranges.last().is_some_and(|range| range.last.is_ipv6()),
        "IPv6 comes last"
    );
}

#[test]
fn public_addresses_are_allowed() {
    let ranges = refused_ranges();

    for public in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111", "2a00:1450::1"] {
        assert_allowed(address(public), &ranges);
    }
}
