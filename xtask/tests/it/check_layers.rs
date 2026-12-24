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
fn expected_violations() -> [Violation; 6] {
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
            from: "shell".into(),
            from_layer: Layer::Binary,
            to: "bw-app".into(),
            to_layer: Layer::App,
        },
        // The platform layer depends on no workspace crate; the fixture's
        // client depending on it is no violation.
        Violation::ForbiddenEdge {
            from: "bw-private".into(),
            from_layer: Layer::Platform,
            to: "bw-core".into(),
            to_layer: Layer::Core,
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
