//! The ports a torrent may not make the engine reach: the Fetch
//! standard's blocked ports, and none beside them.

use bw_core::net::{BLOCKED_PORTS, is_blocked_port};

#[test]
fn every_port_of_the_fetch_list_is_blocked_and_its_neighbours_are_not() {
    assert_eq!(BLOCKED_PORTS.len(), 83);
    assert!(BLOCKED_PORTS.is_sorted(), "the table is sorted");
    for port in BLOCKED_PORTS {
        assert!(is_blocked_port(port), "{port} is blocked");
    }
    for port in [2, 24, 80, 443, 1024, 6670, 6881, 8080, 10081, 51413] {
        assert!(!is_blocked_port(port), "{port} is not blocked");
    }
}
