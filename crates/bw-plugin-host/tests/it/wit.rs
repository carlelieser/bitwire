//! `wit/` resolves against its vendored WASI packages, and every world
//! builds into a component that validates (PLUGINS §6).

use crate::support;

use bw_plugin_host::wit::{API_VERSION, PACKAGE, WASI_VERSION};
use wasmparser::{Parser, Payload};

const WORLDS: [&str; 7] = [
    "base",
    "resolver-plugin",
    "signer-plugin",
    "post-processor-plugin",
    "notifier-plugin",
    "event-plugin",
    "scheduled-plugin",
];

fn exports(component: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    for payload in Parser::new(0).parse_all(component) {
        if let Payload::ComponentExportSection(section) = payload.expect("component parses") {
            names.extend(
                section
                    .into_iter()
                    .map(|export| export.expect("export").name.full_name().into_owned()),
            );
        }
    }
    names
}

#[test]
fn the_package_is_the_version_the_host_implements() {
    let (resolve, package) = support::resolve();
    let name = &resolve.packages[package].name;
    assert_eq!(format!("{}:{}", name.namespace, name.name), PACKAGE);
    assert_eq!(
        name.version.as_ref().map(ToString::to_string).as_deref(),
        Some(API_VERSION)
    );
}

#[test]
fn the_vendored_wasi_packages_are_one_release() {
    let (resolve, _) = support::resolve();
    let wasi: Vec<String> = resolve
        .packages
        .iter()
        .map(|(_, package)| &package.name)
        .filter(|name| name.namespace == "wasi")
        .map(|name| name.version.as_ref().map(ToString::to_string).unwrap_or_default())
        .collect();
    assert_eq!(wasi.len(), 6, "cli, clocks, filesystem, io, random, sockets");
    assert!(wasi.iter().all(|version| version == WASI_VERSION), "{wasi:?}");
}

#[test]
fn every_world_builds_a_valid_component() {
    for world in WORLDS {
        let component = support::component(world);
        let names = exports(&component);
        let lifecycle = format!("{PACKAGE}/lifecycle@{API_VERSION}");
        assert!(names.contains(&lifecycle), "{world} exports {names:?}");
    }
}

#[test]
fn a_kind_world_exports_its_interface() {
    let names = exports(&support::component("resolver-plugin"));
    assert!(
        names.contains(&format!("{PACKAGE}/resolver@{API_VERSION}")),
        "{names:?}"
    );
}
