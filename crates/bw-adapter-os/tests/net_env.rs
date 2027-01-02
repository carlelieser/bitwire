//! The "no route" answers are each system's own error codes, so every
//! runner feeds its own.

use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr};

use bw_adapter_os::{OsNetEnv, Routes, SystemRoutes};
use bw_core::ports::NetEnvPort;

#[cfg(target_os = "linux")]
const NO_ROUTE: [i32; 3] = [101, 113, 99];
#[cfg(target_os = "macos")]
const NO_ROUTE: [i32; 3] = [51, 65, 49];
#[cfg(windows)]
const NO_ROUTE: [i32; 3] = [10051, 10065, 10049];

#[derive(Clone, Copy)]
enum Reply {
    Route,
    Os(i32),
    Refused,
}

struct Answers {
    v4: Reply,
    v6: Reply,
}

impl Routes for Answers {
    fn route_to(&self, target: IpAddr) -> io::Result<()> {
        match if target.is_ipv4() { self.v4 } else { self.v6 } {
            Reply::Route => Ok(()),
            Reply::Os(code) => Err(io::Error::from_raw_os_error(code)),
            Reply::Refused => Err(ErrorKind::PermissionDenied.into()),
        }
    }
}

fn is_online(v4: Reply, v6: Reply) -> bool {
    OsNetEnv::over(Answers { v4, v6 }).is_online()
}

#[test]
fn no_route_over_either_family_is_offline_whichever_error_says_so() {
    for code in NO_ROUTE {
        assert!(!is_online(Reply::Os(code), Reply::Os(code)), "code {code}");
    }
    assert!(!is_online(Reply::Os(NO_ROUTE[0]), Reply::Os(NO_ROUTE[2])));
}

#[test]
fn a_route_over_one_family_is_online() {
    let none = Reply::Os(NO_ROUTE[0]);

    assert!(is_online(Reply::Route, none));
    assert!(is_online(none, Reply::Route));
}

#[test]
fn an_error_that_names_no_route_does_not_make_the_machine_offline() {
    assert!(is_online(Reply::Refused, Reply::Refused));
    assert!(is_online(Reply::Refused, Reply::Os(NO_ROUTE[0])));
}

#[test]
fn the_system_routes_to_itself() {
    assert!(SystemRoutes.route_to(IpAddr::V4(Ipv4Addr::LOCALHOST)).is_ok());
}

// Real-network check, not part of the normal suite: with
// BW_NETENV_OFFLINE_PROBE=1 this asserts the real `OsNetEnv` reports
// offline. Run it only after the machine's network is really switched
// off (e.g. macOS: `sudo ifconfig en0 down`; Linux: inside a
// `--network none` container; Windows: no adapter enabled).
#[test]
fn real_os_net_env_reports_offline_with_the_network_off() {
    if std::env::var_os("BW_NETENV_OFFLINE_PROBE").is_none() {
        return;
    }
    assert!(!OsNetEnv::new().is_online());
}
