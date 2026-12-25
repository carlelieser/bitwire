//! Which connections go through the proxy (F-2.5, P-47): the bypass list's
//! four forms, matched on the target before any lookup, loopback always
//! direct, and the proxy host's own form.

use std::net::Ipv4Addr;

use bw_core::proxy::{
    Bypass, InvalidBypass, MAX_BYPASS_ENTRIES, ManualProxy, ProxyKind, ProxySettings, ProxyUse, Route,
    proxy_host,
};
use url::Host;

fn host(text: &str) -> Host<String> {
    Host::parse(text).expect("a host")
}

fn bypass(entries: &[&str]) -> Bypass {
    Bypass::parse(entries.iter().copied()).expect("valid entries")
}

fn covered(entries: &[&str], targets: &[&str]) -> Vec<bool> {
    let list = bypass(entries);
    targets.iter().map(|target| list.covers(&host(target))).collect()
}

fn manual(entries: &[&str]) -> ProxySettings {
    ProxySettings {
        using: ProxyUse::Manual(ManualProxy {
            kind: ProxyKind::Http,
            host: Host::Ipv4(Ipv4Addr::new(10, 0, 0, 1)),
            port: 3128,
            remote_dns: true,
        }),
        bypass: bypass(entries),
    }
}

#[test]
fn a_host_entry_matches_that_host_alone() {
    let targets = [
        "files.example.com",
        "FILES.example.com",
        "a.files.example.com",
        "example.com",
    ];

    assert_eq!(
        covered(&["files.example.com"], &targets),
        [true, true, false, false]
    );
}

#[test]
fn a_domain_entry_matches_it_and_every_name_under_it_on_a_label_boundary() {
    let targets = [
        "example.com",
        "a.example.com",
        "a.b.example.com",
        "badexample.com",
        "example.com.evil",
    ];

    for entry in ["*.example.com", ".example.com"] {
        assert_eq!(
            covered(&[entry], &targets),
            [true, true, true, false, false],
            "{entry}"
        );
    }
}

#[test]
fn an_address_entry_matches_that_address_alone() {
    let targets = ["10.0.0.2", "10.0.0.3", "[2001:db8::5]", "[::ffff:10.0.0.2]"];

    assert_eq!(
        covered(&["10.0.0.2", "2001:db8::5"], &targets),
        [true, false, true, true]
    );
}

#[test]
fn a_range_matches_its_addresses_in_both_families() {
    let targets = ["10.200.3.4", "11.0.0.1", "[fd12::1]", "[fe80::1]", "10.example"];

    assert_eq!(
        covered(&["10.0.0.0/8", "fd00::/8"], &targets),
        [true, false, true, false, false]
    );
    assert_eq!(
        covered(&["0.0.0.0/0"], &["192.0.2.1", "[2001:db8::1]"]),
        [true, false]
    );
}

#[test]
fn loopback_goes_direct_whatever_the_list_says() {
    let proxy = manual(&[]);

    for target in ["localhost", "127.0.0.1", "127.5.5.5", "[::1]"] {
        assert_eq!(proxy.route_for(&host(target)), Route::Direct, "{target}");
    }
    let ProxyUse::Manual(expected) = proxy.using.clone() else {
        unreachable!("a manual proxy")
    };
    assert_eq!(proxy.route_for(&host("files.example")), Route::Through(expected));
}

#[test]
fn a_bypassed_host_goes_direct_and_others_through_the_proxy() {
    let proxy = manual(&["*.internal.example"]);

    let routes = [
        proxy.route_for(&host("nas.internal.example")),
        proxy.route_for(&host("files.example")),
    ];

    assert_eq!(routes[0], Route::Direct);
    assert!(matches!(routes[1], Route::Through(_)));
}

#[test]
fn an_unusable_proxy_routes_nowhere_what_it_would_carry_and_the_rest_direct() {
    let proxy = ProxySettings {
        using: ProxyUse::Unusable,
        bypass: bypass(&["*.internal.example"]),
    };

    assert_eq!(proxy.route_for(&host("files.example")), Route::Unusable);
    assert_eq!(proxy.route_for(&host("10.0.0.1")), Route::Unusable);
    for target in ["nas.internal.example", "localhost", "127.0.0.1", "[::1]"] {
        assert_eq!(proxy.route_for(&host(target)), Route::Direct, "{target}");
    }
}

#[test]
fn entries_are_kept_in_canonical_form_in_their_order_each_once() {
    let list = bypass(&[
        "Files.Example.COM",
        "*.Example.com",
        "[::1]",
        "10.0.0.0/8",
        "files.example.com",
    ]);

    let kept: Vec<&str> = list.entries().collect();

    assert_eq!(kept, ["files.example.com", "*.example.com", "::1", "10.0.0.0/8"]);
}

#[test]
fn an_entry_that_is_none_of_the_four_forms_is_refused() {
    for entry in [
        "",
        "*",
        "a*.example.com",
        "example.com:8080",
        "http://example.com",
        "10.0.0.0/33",
        "fd00::/129",
        "10.0.0.1/x",
    ] {
        let refused = Bypass::parse(["files.example", entry]);

        assert!(
            matches!(refused, Err(InvalidBypass::Entry { position: 2, .. })),
            "{entry}: {refused:?}"
        );
    }
}

#[test]
fn the_list_holds_at_most_its_bound() {
    let names: Vec<String> = (0..=MAX_BYPASS_ENTRIES)
        .map(|index| format!("h{index}.example"))
        .collect();
    let texts = names.iter().map(String::as_str);

    assert!(Bypass::parse(texts.clone().take(MAX_BYPASS_ENTRIES)).is_ok());
    assert_eq!(Bypass::parse(texts), Err(InvalidBypass::TooMany));
}

#[test]
fn a_proxy_host_is_one_name_or_address() {
    let kept: Vec<String> = ["Proxy.Example.com", "10.0.0.1", "::1", "[::1]"]
        .into_iter()
        .map(|text| proxy_host(text).expect("valid host").to_string())
        .collect();

    assert_eq!(kept, ["proxy.example.com", "10.0.0.1", "[::1]", "[::1]"]);
    let long = format!("{}.example", "a".repeat(250));
    for text in [
        "proxy.example.com:8080",
        "a b",
        "user@proxy.example.com",
        "",
        long.as_str(),
    ] {
        assert!(proxy_host(text).is_err(), "{text}");
    }
}

#[test]
fn every_localhost_name_goes_direct() {
    let proxy = manual(&[]);

    for target in ["a.localhost", "b.a.localhost", "localhost."] {
        assert_eq!(proxy.route_for(&host(target)), Route::Direct, "{target}");
    }
    for target in ["localhost.example", "notlocalhost", "foo.notlocalhost"] {
        assert!(
            matches!(proxy.route_for(&host(target)), Route::Through(_)),
            "{target}"
        );
    }
}

#[test]
fn an_ipv4_mapped_range_matches_ipv4_targets_and_the_reverse() {
    let mapped = covered(&["::ffff:10.0.0.0/104"], &["10.1.2.3", "11.0.0.1"]);
    let plain = covered(&["10.0.0.0/8"], &["[::ffff:10.1.2.3]"]);

    assert_eq!(mapped, [true, false]);
    assert_eq!(plain, [true]);
    let kept: Vec<String> = bypass(&["::ffff:10.0.0.0/104"])
        .entries()
        .map(str::to_owned)
        .collect();
    assert_eq!(kept, ["10.0.0.0/8"]);
}

#[test]
fn an_entry_with_a_trailing_dot_is_kept_without_it() {
    let list = bypass(&["files.example.com.", "*.internal.example."]);

    let kept: Vec<&str> = list.entries().collect();

    assert_eq!(kept, ["files.example.com", "*.internal.example"]);
    assert_eq!(
        covered(
            &["files.example.com."],
            &["files.example.com", "files.example.com."]
        ),
        [true, true]
    );
    assert!(Bypass::parse(["example.com.."]).is_err());
}

#[test]
fn an_ipv4_mapped_address_is_kept_as_ipv4_and_matches_both_forms() {
    let kept: Vec<String> = bypass(&["::ffff:10.1.2.3"])
        .entries()
        .map(str::to_owned)
        .collect();

    assert_eq!(kept, ["10.1.2.3"]);
    assert_eq!(
        covered(
            &["::ffff:10.1.2.3"],
            &["10.1.2.3", "[::ffff:10.1.2.3]", "10.1.2.4"]
        ),
        [true, true, false]
    );
}
