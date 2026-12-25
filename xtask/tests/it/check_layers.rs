use std::path::{Path, PathBuf};

use xtask::{Layer, Violation, check_layers};

fn manifest(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

#[test]
fn repository_workspace_follows_layer_rules() {
    let violations = check_layers(&manifest("../Cargo.toml")).expect("load repository metadata");

    assert_eq!(violations, []);
}

/// Every rule the mislayered fixture breaks, once each.
fn expected_violations() -> [Violation; 8] {
    [
        Violation::ForbiddenEdge {
            from: "bw-core".into(),
            from_layer: Layer::Core,
            to: "bw-adapter-http".into(),
            to_layer: Layer::Adapter,
        },
        Violation::ForbiddenExternal {
            from: "bw-core".into(),
            layer: Layer::Core,
            dependency: "tokio".into(),
        },
        Violation::ForbiddenEdge {
            from: "bw-adapter-http".into(),
            from_layer: Layer::Adapter,
            to: "bw-testkit".into(),
            to_layer: Layer::TestSupport,
        },
        Violation::Unclassified {
            package: "bw-mystery".into(),
        },
        // Crates in apps/ are executables: they may not reach past the client layer.
        Violation::ForbiddenEdge {
            from: "bitwire-desktop".into(),
            from_layer: Layer::Binary,
            to: "bw-app".into(),
            to_layer: Layer::App,
        },
        // Of the adapters, the desktop shell may use bw-integrate alone (A-102 A9, A-150).
        Violation::ForbiddenEdge {
            from: "bitwire-desktop".into(),
            from_layer: Layer::Binary,
            to: "bw-adapter-http".into(),
            to_layer: Layer::Adapter,
        },
        // No other executable may: the engine and the CLI have no login item.
        Violation::ForbiddenEdge {
            from: "bitwired".into(),
            from_layer: Layer::Binary,
            to: "bw-integrate".into(),
            to_layer: Layer::Adapter,
        },
        Violation::ForbiddenEdge {
            from: "bitwire".into(),
            from_layer: Layer::Binary,
            to: "bw-integrate".into(),
            to_layer: Layer::Adapter,
        },
    ]
}

#[test]
fn mislayered_workspace_reports_every_violation() {
    let fixture = manifest("tests/fixtures/mislayered/Cargo.toml");

    let violations = check_layers(&fixture).expect("load fixture metadata");

    let expected = expected_violations();
    for violation in &expected {
        assert!(
            violations.contains(violation),
            "missing {violation:?} in {violations:?}"
        );
    }
    assert_eq!(
        violations.len(),
        expected.len(),
        "unexpected extra violations: {violations:?}"
    );
}
