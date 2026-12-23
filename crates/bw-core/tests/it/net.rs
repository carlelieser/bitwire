//! Which addresses are public: loopback, private, shared, link-local,
//! documentation, reserved, and multicast ones in IPv4 and IPv6 are not,
//! nor IPv4 ones carried in IPv6.

use std::net::IpAddr;

use bw_core::net::is_public_address;

#[test]
fn only_public_addresses_are_public() {
    let public = [
        "8.8.8.8",
        "203.0.114.1",
        "2606:4700::1111",
        "2002:808:808::1",
        "::ffff:1.1.1.1",
    ];
    let local = [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.1.1",
        "100.64.0.1",
        "0.0.0.0",
        "255.255.255.255",
        "224.0.0.1",
        "192.0.0.8",
        "198.18.0.1",
        "203.0.113.9",
        "240.0.0.1",
        "::1",
        "::",
        "fe80::1",
        "fd00::1",
        "ff02::1",
        "2001:db8::1",
        "::ffff:192.168.0.1",
        "2002:c0a8:101::1",
        "64:ff9b::a00:1",
    ];
    for address in public {
        assert!(is_public_address(parse(address)), "{address} is public");
    }
    for address in local {
        assert!(!is_public_address(parse(address)), "{address} is not public");
    }
}

fn parse(address: &str) -> IpAddr {
    address.parse().expect("address")
}
