//! An address block in prefix form, and the inclusive range it covers.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// An address and how many of its leading bits name the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefix {
    network: IpAddr,
    prefix_len: u8,
}

/// The first and last address of a block, both inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddressRange {
    pub first: IpAddr,
    pub last: IpAddr,
}

pub(super) const fn v4(octets: [u8; 4], prefix_len: u8) -> Prefix {
    let [a0, a1, a2, a3] = octets;
    Prefix {
        network: IpAddr::V4(Ipv4Addr::new(a0, a1, a2, a3)),
        prefix_len,
    }
}

pub(super) const fn v6(segments: [u16; 8], prefix_len: u8) -> Prefix {
    let [s0, s1, s2, s3, s4, s5, s6, s7] = segments;
    Prefix {
        network: IpAddr::V6(Ipv6Addr::new(s0, s1, s2, s3, s4, s5, s6, s7)),
        prefix_len,
    }
}

impl Prefix {
    pub const fn network(&self) -> IpAddr {
        self.network
    }

    pub const fn prefix_len(&self) -> u8 {
        self.prefix_len
    }

    pub fn contains(&self, address: IpAddr) -> bool {
        let is_same_family = address.is_ipv4() == self.network.is_ipv4();
        is_same_family && bits(address) & !self.host_mask() == self.first_bits()
    }

    pub fn range(&self) -> AddressRange {
        AddressRange {
            first: like(self.network, self.first_bits()),
            last: like(self.network, self.last_bits()),
        }
    }

    pub(super) fn first_bits(&self) -> u128 {
        bits(self.network) & !self.host_mask()
    }

    pub(super) fn last_bits(&self) -> u128 {
        self.first_bits() | self.host_mask()
    }

    fn host_mask(&self) -> u128 {
        let host_bits = width(self.network) - u32::from(self.prefix_len);
        u128::MAX.checked_shr(128 - host_bits).unwrap_or(0)
    }
}

impl fmt::Display for Prefix {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.network, self.prefix_len)
    }
}

fn bits(address: IpAddr) -> u128 {
    match address {
        IpAddr::V4(address) => u128::from(address.to_bits()),
        IpAddr::V6(address) => address.to_bits(),
    }
}

/// The address of `family`'s kind whose bits are `value`.
pub(super) fn like(family: IpAddr, value: u128) -> IpAddr {
    match family {
        IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::from_bits(value as u32)),
        IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::from_bits(value)),
    }
}

fn width(address: IpAddr) -> u32 {
    if address.is_ipv4() { 32 } else { 128 }
}
