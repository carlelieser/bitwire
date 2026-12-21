use std::net::{IpAddr, Ipv4Addr};

use bw_adapter_os::has_route;

#[test]
fn the_machine_routes_to_itself() {
    assert!(has_route(IpAddr::V4(Ipv4Addr::LOCALHOST)));
}
