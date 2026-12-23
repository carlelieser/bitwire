//! Host patterns and the hosts they cover (PLUGINS §4), and the shared
//! `grants` cases of `api/plugin-ui-cases.json`, which the client reads too.

use bw_core::plugin::Capability;
use bw_plugin_host::manifest::{Host, HostGlob, Hosts, Manifest, ManifestErrorKind, Place, Scope, UrlGlob};
use serde_json::{Value, json};
use url::Url;

const CASES: &str = include_str!("../../../../api/plugin-ui-cases.json");

fn capability(name: &Value) -> Capability {
    name.as_str()
        .and_then(Capability::from_name)
        .expect("a grant names network or sockets")
}

fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str)
}

/// The scope a case's capability view shows, its patterns read as a
/// manifest's are: one the manifest would refuse covers nothing.
fn scope(capability: Capability, view: &Value) -> Scope {
    let hosts = match view["isAnyHost"].as_bool() {
        Some(true) => Hosts::Any,
        _ => Hosts::Listed(strings(&view["hosts"]).filter_map(HostGlob::parse).collect()),
    };
    let ports = view["ports"].as_array().into_iter().flatten();
    let ports = ports
        .filter_map(|port| u16::try_from(port.as_u64()?).ok())
        .collect();
    match capability {
        Capability::Network => Scope::Network {
            hosts,
            is_local: false,
        },
        _ => Scope::Sockets { hosts, ports },
    }
}

/// Whether a host an earlier field added names the place.
fn is_field_place(view: &Value, place: &Place) -> bool {
    let entries = view["fieldHosts"].as_array().into_iter().flatten();
    entries.into_iter().any(|entry| {
        let is_host = entry["host"].as_str().and_then(Host::parse).as_ref() == Some(&place.host);
        let port = entry["port"].as_u64().and_then(|port| u16::try_from(port).ok());
        is_host && (place.capability == Capability::Network || port == place.port)
    })
}

fn is_reached(place: &Place, capabilities: &[Value]) -> bool {
    capabilities
        .iter()
        .filter(|view| capability(&view["name"]) == place.capability && view["state"] != "unavailable")
        .any(|view| {
            scope(place.capability, &view["scope"]).reaches(place) || is_field_place(&view["scope"], place)
        })
}

fn asked(case: &Value) -> Vec<Value> {
    let capabilities = case["capabilities"].as_array().cloned().unwrap_or_default();
    let mut places: Vec<Place> = Vec::new();
    for field in case["fields"].as_array().into_iter().flatten() {
        let Some(place) = Place::of_address(
            capability(&field["grant"]),
            field["url"].as_str().unwrap_or_default(),
        ) else {
            continue;
        };
        if !is_reached(&place, &capabilities) && !places.contains(&place) {
            places.push(place);
        }
    }
    places.iter().map(shown).collect()
}

fn shown(place: &Place) -> Value {
    let mut shown = json!({ "grant": place.capability.name(), "host": place.host.as_str() });
    if let Some(port) = place.port {
        shown["port"] = json!(port);
    }
    shown
}

#[test]
fn every_grants_case_is_read_as_the_client_reads_it() {
    let cases: Value = serde_json::from_str(CASES).expect("the cases parse");
    for case in cases["grants"].as_array().expect("grants") {
        assert_eq!(Value::Array(asked(case)), case["asked"], "{}", case["about"]);
    }
}

const REFUSED_PATTERNS: [&str; 9] = [
    "*.1",
    "*.0.1",
    "*.com",
    "0x7f.1",
    "2130706433",
    "Example.com",
    "good.com.",
    "a..b",
    "*.*.example.com",
];

#[test]
fn a_pattern_is_a_canonical_host_or_a_wildcard_over_a_domain() {
    for text in REFUSED_PATTERNS {
        assert_eq!(HostGlob::parse(text), None, "{text}");
    }
    let long_label = format!("{}.example", "a".repeat(64));
    let long_name = vec!["a".repeat(63); 4].join(".");
    for text in [long_label, long_name] {
        assert_eq!(HostGlob::parse(&text), None, "{text}");
    }
    for text in ["*.example.com", "127.0.0.1", "xn--bcher-kva.example", "*"] {
        assert!(HostGlob::parse(text).is_some(), "{text}");
    }
}

#[test]
fn a_manifest_refuses_a_wildcard_over_a_top_level_domain() {
    let text = format!(
        "{}\n[capabilities]\nnetwork = {{ hosts = [\"*.com\"] }}\n",
        crate::support::plugin_table()
    );
    let error = Manifest::parse(&text).expect_err("refused");
    assert_eq!(error.kind, ManifestErrorKind::InvalidGlob);
    assert_eq!(error.path, "capabilities.network.hosts[0]");
}

#[test]
fn a_wildcard_covers_subdomains_never_an_address() {
    let glob = HostGlob::parse("*.example.com").expect("pattern");
    let covers = |text: &str| glob.covers(&Host::parse(text).expect("host"));
    assert!(covers("a.example.com"));
    assert!(!covers("example.com"));
    assert!(!covers("aexample.com"));
    let exact = HostGlob::parse("127.0.0.1").expect("pattern");
    assert!(exact.covers(&Host::parse("0x7f.1").expect("host")));
}

#[test]
fn a_match_glob_does_not_match_a_host_with_two_trailing_dots() {
    let glob = UrlGlob::parse("https://good.com/*").expect("glob");
    assert!(glob.is_match(&Url::parse("https://good.com./a").expect("url")));
    assert!(!glob.is_match(&Url::parse("https://good.com../a").expect("url")));
    assert_eq!(UrlGlob::parse("https://*.com/*"), None);
}
