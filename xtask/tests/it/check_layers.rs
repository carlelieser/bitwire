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

/// A dependency the fixture's `from` may not have on `to`.
fn edge((from, from_layer): (&str, Layer), (to, to_layer): (&str, Layer)) -> Violation {
    Violation::ForbiddenEdge {
        from: from.into(),
        from_layer,
        to: to.into(),
        to_layer,
    }
}

/// Every rule the mislayered fixture breaks, once each.
fn expected_violations() -> [Violation; 10] {
    [
        edge(("bw-core", Layer::Core), ("bw-adapter-http", Layer::Adapter)),
        Violation::ForbiddenExternal {
            from: "bw-core".into(),
            layer: Layer::Core,
            dependency: "tokio".into(),
        },
        edge(
            ("bw-adapter-http", Layer::Adapter),
            ("bw-testkit", Layer::TestSupport),
        ),
        Violation::Unclassified {
            package: "bw-mystery".into(),
        },
        // Crates in apps/ are executables: they may not reach past the client layer.
        edge(("bitwire-desktop", Layer::Binary), ("bw-app", Layer::App)),
        // Of the adapters, the desktop shell may use bw-integrate alone (A-102 A9, A-150).
        edge(
            ("bitwire-desktop", Layer::Binary),
            ("bw-adapter-http", Layer::Adapter),
        ),
        // No other executable may: the engine and the CLI have no login item.
        edge(("bitwired", Layer::Binary), ("bw-integrate", Layer::Adapter)),
        edge(("bitwire", Layer::Binary), ("bw-integrate", Layer::Adapter)),
        // Nor any other crate, so none reaches it through another: the
        // engine's own edge is refused (the CLI may use the engine).
        edge(
            ("bw-engine", Layer::Composition),
            ("bw-integrate", Layer::Adapter),
        ),
        // The platform layer depends on no workspace crate; the fixture's
        // client depending on it is no violation.
        edge(("bw-private", Layer::Platform), ("bw-core", Layer::Core)),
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
