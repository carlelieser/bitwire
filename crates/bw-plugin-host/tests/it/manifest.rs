//! The manifest format of PLUGINS §3.1: what parses, and to what.

use crate::support;

use std::time::Duration;

use bw_core::locator::{Handles, Locator};
use bw_core::plugin::{Capability, ExtensionKind};
use bw_plugin_host::manifest::{EngineAccess, ExtensionSettings, Host, Hosts, Manifest, PostScope, Scope};

const FULL: &str = r#"
[plugin]
id          = "dev.example.github-releases"
name        = "GitHub Releases"
version     = "1.2.0"
description = "Resolve GitHub release pages into their assets."
authors     = ["Example Dev <dev@example.dev>"]
license     = "MIT"
homepage    = "https://github.com/example/bw-github-releases"
api         = "1.0.0-rc.1"
min-engine  = "0.2.0"

[[extension]]
kind  = "resolver"
name  = "releases"
match = ["https://github.com/*/*/releases/*"]
extensions = [".NZB"]

[[extension]]
kind     = "scheduled"
name     = "watch"
interval = "6h"

[[extension]]
kind  = "post-processor"
name  = "verify-assets"
scope = "job"

[[extension]]
kind  = "ui"

[capabilities]
network     = { hosts = ["github.com", "*.githubusercontent.com"] }
credentials = { keys = ["github-token"], purpose = "Raise API rate limits" }
storage     = { quota = "1MiB" }
engine      = { jobs = "write" }
exec        = { programs = ["gpg"], optional = true }
files.read  = {}

[limits]
memory   = "128MiB"
timeout  = "20s"
"#;

fn url(text: &str) -> Locator {
    Locator::parse(text).expect("locator")
}

#[test]
fn the_specification_example_parses() {
    let manifest = Manifest::parse(FULL).expect("parses");
    assert_eq!(manifest.plugin.id.as_str(), "dev.example.github-releases");
    assert_eq!(manifest.plugin.min_engine.to_string(), "0.2.0");
    let kinds: Vec<_> = manifest
        .extensions
        .iter()
        .map(|extension| extension.kind)
        .collect();
    let expected = [
        ExtensionKind::Resolver,
        ExtensionKind::Scheduled,
        ExtensionKind::PostProcessor,
        ExtensionKind::Ui,
    ];
    assert_eq!(kinds, expected);
    assert_eq!(manifest.extensions[3].name.as_str(), "main");
    assert_eq!(
        manifest.extensions[2].settings,
        ExtensionSettings::PostProcessor(PostScope::Job)
    );
    let scheduled = ExtensionSettings::Scheduled {
        interval: Duration::from_secs(6 * 3600),
        is_run_on_start: false,
    };
    assert_eq!(manifest.extensions[1].settings, scheduled);
    assert_eq!(manifest.limits.memory, 128 << 20);
    assert_eq!(manifest.limits.timeout, Some(Duration::from_secs(20)));
}

#[test]
fn capabilities_carry_their_scopes() {
    let manifest = Manifest::parse(FULL).expect("parses");
    let exec = manifest.request(Capability::Exec).expect("exec");
    assert!(exec.is_optional);
    let engine = manifest.request(Capability::EngineJobs).expect("engine.jobs");
    assert_eq!(engine.scope, Scope::EngineJobs(EngineAccess::Write));
    assert_eq!(
        manifest.request(Capability::Storage).expect("storage").scope,
        Scope::Storage { quota: 1 << 20 }
    );
    assert!(manifest.request(Capability::FilesRead).is_some());
    let Scope::Network {
        hosts: Hosts::Listed(hosts),
        is_local: false,
    } = &manifest.request(Capability::Network).expect("network").scope
    else {
        panic!("network scope");
    };
    let host = |text| Host::parse(text).expect("host");
    assert!(hosts[1].covers(&host("objects.githubusercontent.com")));
    assert!(!hosts[1].covers(&host("githubusercontent.com")));
    assert!(manifest.request(Capability::Notify).is_none());
}

#[test]
fn a_resolver_claims_by_glob_extension_and_magnet() {
    let manifest = Manifest::parse(FULL).expect("parses");
    let ExtensionSettings::Resolver(dispatch) = &manifest.extensions[0].settings else {
        panic!("resolver");
    };
    assert_eq!(
        dispatch.handles(&url("https://github.com/a/b/releases/tag/v1")),
        Handles::Host
    );
    assert_eq!(
        dispatch.handles(&url("https://github.com/a/b/issues")),
        Handles::No
    );
    assert_eq!(
        dispatch.handles(&url("https://example.com/feed/a.nzb")),
        Handles::Scheme
    );
    assert_eq!(dispatch.handles(&url("file:///tmp/A.NZB")), Handles::Scheme);
    assert_eq!(dispatch.resolve_again_depth, 1);
    let magnet = url("magnet:?xt=urn:btih:c12fe1c06bba254a9dc9f519b335aa7c1367a88a");
    assert_eq!(dispatch.handles(&magnet), Handles::No);
}

#[test]
fn a_scheme_only_glob_claims_the_scheme() {
    let manifest = support::with_extension(
        r#"kind = "resolver"
match = ["ipfs://*"]
magnet = true
mime = ["application/x-nzb"]"#,
    );
    let manifest = Manifest::parse(&manifest).expect("parses");
    let ExtensionSettings::Resolver(dispatch) = &manifest.extensions[0].settings else {
        panic!("resolver");
    };
    assert_eq!(dispatch.handles(&url("ipfs://bafy/a.iso")), Handles::Scheme);
    let magnet = url("magnet:?xt=urn:btih:c12fe1c06bba254a9dc9f519b335aa7c1367a88a");
    assert_eq!(dispatch.handles(&magnet), Handles::Scheme);
    assert!(dispatch.handles_mime(&"application/x-nzb; charset=utf-8".parse().expect("mime")));
}
