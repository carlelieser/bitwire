use std::net::{IpAddr, Ipv4Addr};

use bw_adapter_os::{Routes, SystemRoutes};

#[test]
fn the_machine_routes_to_itself() {
    assert!(SystemRoutes.route_to(IpAddr::V4(Ipv4Addr::LOCALHOST)).is_ok());
}
