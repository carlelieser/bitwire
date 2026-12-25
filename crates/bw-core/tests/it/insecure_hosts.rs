//! `tls.insecure_hosts` entries: exact host names and IP addresses only,
//! matched without regard to case or port.

use bw_core::insecure_hosts::InsecureHosts;
use url::Url;

fn hosts(entries: &[&str]) -> InsecureHosts {
    InsecureHosts::parse(entries.iter().copied()).expect("valid entries")
}

fn url(text: &str) -> Url {
    Url::parse(text).expect("valid URL")
}

#[test]
fn entries_are_kept_in_canonical_form_once_each() {
    let listed = hosts(&["NAS.Local", "nas.local", "10.0.0.2", "[::1]", "BÜCHER.example"]);

    assert_eq!(
        listed.names().collect::<Vec<_>>(),
        ["10.0.0.2", "[::1]", "nas.local", "xn--bcher-kva.example"]
    );
}

#[test]
fn a_listed_host_covers_itself_on_any_port_and_in_any_case() {
    let listed = hosts(&["nas.local", "10.0.0.2", "[::1]"]);

    assert!(listed.covers(&url("https://NAS.local/file.iso")));
    assert!(listed.covers(&url("https://nas.local:8443/file.iso")));
    assert!(listed.covers(&url("https://10.0.0.2/file.iso")));
    assert!(listed.covers(&url("https://[0:0::1]:9000/file.iso")));
}

#[test]
fn a_listed_host_covers_no_other_host() {
    let listed = hosts(&["example.com", "10.0.0.2"]);

    for other in [
        "https://www.example.com/",
        "https://com/",
        "https://example.com.evil.test/",
        "https://example.org/",
        "https://10.0.0.20/",
        "https://10.0.0.3/",
    ] {
        assert!(!listed.covers(&url(other)), "{other}");
    }
}

#[test]
fn an_empty_list_covers_nothing() {
    let listed = InsecureHosts::default();

    assert!(listed.is_empty());
    assert!(!listed.covers(&url("https://localhost/")));
}

#[test]
fn entries_that_are_not_one_exact_host_are_refused() {
    let refused = [
        ("", "is empty"),
        ("*.example.com", "is a wildcard; list each host name"),
        ("*", "is a wildcard; list each host name"),
        (
            "example.com:443",
            "is not a host name alone, without a scheme, port, or path",
        ),
        (
            "https://example.com",
            "is not a host name alone, without a scheme, port, or path",
        ),
        (
            "10.0.0.0/8",
            "is not a host name alone, without a scheme, port, or path",
        ),
        (
            "user@example.com",
            "is not a host name alone, without a scheme, port, or path",
        ),
        ("[::1]:443", "is not a host name or IP address"),
        ("exa mple.com", "is not a host name or IP address"),
        (" example.com", "is not a host name or IP address"),
        (".example.com", "is not a host name or IP address"),
        ("example..com", "is not a host name or IP address"),
        ("example.com.", "is not a host name or IP address"),
        ("ex!ample.com", "is not a host name or IP address"),
        ("10.0.0.256", "is not a host name or IP address"),
    ];
    for (entry, reason) in refused {
        let error = InsecureHosts::parse(["fine.example", entry]).expect_err(entry);
        assert_eq!((error.position, error.reason), (2, reason), "{entry}");
        assert!(!error.to_string().contains(entry) || entry.is_empty(), "{error}");
    }
}
