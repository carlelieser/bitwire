//! The address filter of a session that allows only public peers, read
//! back from libtorrent (A-79): built from bw-core's table of addresses
//! that are not globally reachable, with no list of its own.

use std::net::IpAddr;

use bw_adapter_torrent::session::{Session, Settings};
use bw_core::special_addresses::{
    ALSO_REFUSED, AddressRange, GLOBALLY_REACHABLE_INSIDE, NOT_GLOBALLY_REACHABLE, refused_ranges,
};

use crate::support::session::clock;

/// Each address and whether the filter must refuse it.
type Cases = Vec<(IpAddr, bool)>;

/// Checks every case against one session's filter, naming each wrong one.
async fn assert_filtered(cases: Cases) {
    let settings = Settings {
        is_local_peers: false,
        ..Settings::loopback()
    };
    let session = Session::start(&settings, clock()).await.expect("starts");
    let addresses: Vec<IpAddr> = cases.iter().map(|(address, _)| *address).collect();
    let refused = session.refuses(&addresses).await.expect("the filter is read");
    session.shutdown().await;
    let wrong: Vec<String> = cases
        .iter()
        .zip(&refused)
        .filter(|((_, is_refused), refused)| is_refused != *refused)
        .map(|((address, is_refused), _)| format!("{address} should be {}", verdict(*is_refused)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn verdict(is_refused: bool) -> &'static str {
    if is_refused { "refused" } else { "allowed" }
}

fn ends(range: AddressRange, is_refused: bool) -> [(IpAddr, bool); 2] {
    [(range.first, is_refused), (range.last, is_refused)]
}

fn address(text: &str) -> IpAddr {
    text.parse().expect("an address")
}

fn bits(address: IpAddr) -> u128 {
    match address {
        IpAddr::V4(address) => u128::from(address.to_bits()),
        IpAddr::V6(address) => address.to_bits(),
    }
}

/// The address just before or just after `address`, in its own family.
fn beside(address: IpAddr, is_after: bool) -> Option<IpAddr> {
    let value = bits(address);
    let next = if is_after {
        value.checked_add(1)
    } else {
        value.checked_sub(1)
    }?;
    match address {
        IpAddr::V4(_) => u32::try_from(next).ok().map(|next| IpAddr::V4(next.into())),
        IpAddr::V6(_) => Some(IpAddr::V6(next.into())),
    }
}

#[tokio::test]
async fn every_row_of_the_table_is_refused_at_both_ends() {
    let rows = NOT_GLOBALLY_REACHABLE.iter().chain(ALSO_REFUSED);

    assert_filtered(rows.flat_map(|row| ends(row.prefix.range(), true)).collect()).await;
}

#[tokio::test]
async fn an_ipv4_address_inside_ipv6_is_judged_as_ipv4() {
    assert_filtered(vec![
        (address("::ffff:10.0.0.1"), true),
        (address("64:ff9b::10.0.0.1"), true),
        (address("::ffff:8.8.8.8"), false),
        (address("64:ff9b::8.8.8.8"), false),
    ])
    .await;
}

#[tokio::test]
async fn a_globally_reachable_block_inside_a_refused_one_is_allowed() {
    let holes = GLOBALLY_REACHABLE_INSIDE.iter();

    assert_filtered(holes.flat_map(|row| ends(row.prefix.range(), false)).collect()).await;
}

#[tokio::test]
async fn the_public_address_on_each_side_of_every_refused_range_is_allowed() {
    let mut cases = Cases::new();
    for range in refused_ranges() {
        cases.extend(ends(range, true));
        let outside = [beside(range.first, false), beside(range.last, true)];
        cases.extend(outside.into_iter().flatten().map(|address| (address, false)));
    }

    assert_filtered(cases).await;
}
