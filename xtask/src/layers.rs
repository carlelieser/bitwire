use std::collections::HashMap;
use std::fmt;
use std::path::Path;

use crate::metadata::{Dependency, Package, Workspace};

/// Architectural layer of a workspace crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Platform,
    Core,
    Runtime,
    Adapter,
    App,
    Api,
    Client,
    TestSupport,
    Composition,
    Binary,
    Tooling,
}

const NAMED: &[(&str, Layer)] = &[
    ("bw-private", Layer::Platform),
    ("bw-core", Layer::Core),
    ("bw-runtime", Layer::Runtime),
    ("bw-app", Layer::App),
    ("bw-rpc", Layer::Api),
    ("bw-rpc-client", Layer::Client),
    // Shared by the three processes that write crash reports, as the client is.
    ("bw-crash", Layer::Client),
    ("bw-testkit", Layer::TestSupport),
    ("bw-engine", Layer::Composition),
    ("bw-plugin-host", Layer::Adapter),
    ("bw-integrate", Layer::Adapter),
    ("xtask", Layer::Tooling),
];

const PREFIXED: &[(&str, Layer)] = &[("bw-adapter-", Layer::Adapter), ("bw-store-", Layer::Adapter)];

/// Folders whose crates are executables: `bins/` and the app shells in `apps/`.
const BINARY_DIRS: &[&str] = &["bins", "apps"];

/// Each executable that may use an adapter itself, not through the
/// composition root, with that adapter: the desktop shell writes Bitwire's
/// place in the OS, its login item (A-102 A9, A-150). The adapter is that
/// executable's alone: no other crate may depend on it, the composition
/// root included, so none reaches it through another crate either (nothing
/// may depend on an executable).
const BINARY_ADAPTERS: &[(&str, &str)] = &[("bitwire-desktop", "bw-integrate")];

/// The layers each layer may depend on. An executable may use the platform
/// layer itself, as the shell does for its checked data folder (A-160 Q2):
/// the platform layer depends on no workspace crate, so no edge to it can
/// reach past another layer.
const ALLOWED: &[(Layer, &[Layer])] = &[
    (Layer::Platform, &[]),
    (Layer::Core, &[Layer::Platform]),
    (Layer::Runtime, &[Layer::Core]),
    (Layer::Adapter, &[Layer::Platform, Layer::Core, Layer::Runtime]),
    (Layer::App, &[Layer::Core]),
    (Layer::Api, &[Layer::Platform, Layer::Core, Layer::App]),
    (Layer::Client, &[Layer::Platform, Layer::Core]),
    (Layer::TestSupport, &[Layer::Core, Layer::Runtime]),
    (
        Layer::Composition,
        &[
            Layer::Platform,
            Layer::Core,
            Layer::Runtime,
            Layer::Adapter,
            Layer::App,
            Layer::Api,
        ],
    ),
    (
        Layer::Binary,
        &[Layer::Platform, Layer::Core, Layer::Client, Layer::Composition],
    ),
    (Layer::Tooling, &[]),
];

const FORBIDDEN_EXTERNAL: &[(Layer, &[&str])] = &[(
    Layer::Core,
    &[
        "tokio",
        "async-std",
        "smol",
        "mio",
        "hyper",
        "reqwest",
        "rusqlite",
    ],
)];

/// A breach of the dependency rules.
#[derive(Debug, PartialEq, Eq)]
pub enum Violation {
    Unclassified {
        package: String,
    },
    ForbiddenEdge {
        from: String,
        from_layer: Layer,
        to: String,
        to_layer: Layer,
    },
    ForbiddenExternal {
        from: String,
        layer: Layer,
        dependency: String,
    },
}

impl fmt::Display for Violation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unclassified { package } => {
                write!(formatter, "{package} has no layer; add it to xtask/src/layers.rs")
            }
            Self::ForbiddenEdge {
                from,
                from_layer,
                to,
                to_layer,
            } => write!(
                formatter,
                "{from} ({from_layer:?}) must not depend on {to} ({to_layer:?})"
            ),
            Self::ForbiddenExternal {
                from,
                layer,
                dependency,
            } => {
                write!(formatter, "{from} ({layer:?}) must not depend on {dependency}")
            }
        }
    }
}

struct Origin<'a> {
    name: &'a str,
    layer: Layer,
}

type Layers<'a> = HashMap<&'a str, Layer>;

pub(crate) fn check(workspace: &Workspace) -> Vec<Violation> {
    let layers: Layers<'_> = workspace
        .packages
        .iter()
        .filter_map(|package| classify(package).map(|layer| (package.name.as_str(), layer)))
        .collect();
    workspace
        .packages
        .iter()
        .flat_map(|package| check_package(package, &layers))
        .collect()
}

fn check_package(package: &Package, layers: &Layers<'_>) -> Vec<Violation> {
    let Some(&layer) = layers.get(package.name.as_str()) else {
        return vec![Violation::Unclassified {
            package: package.name.clone(),
        }];
    };
    let origin = Origin {
        name: &package.name,
        layer,
    };
    // A crate's dependency on itself, to turn on a feature for its own
    // tests, crosses no layer.
    package
        .dependencies
        .iter()
        .filter(|dependency| dependency.name != package.name)
        .filter_map(|dependency| check_dependency(&origin, dependency, layers))
        .collect()
}

fn check_dependency(origin: &Origin<'_>, dependency: &Dependency, layers: &Layers<'_>) -> Option<Violation> {
    match layers.get(dependency.name.as_str()) {
        Some(_) if is_binary_adapter(origin, &dependency.name) => None,
        Some(&target)
            if is_reserved(&dependency.name) || !is_allowed(origin.layer, target, dependency.is_dev()) =>
        {
            Some(Violation::ForbiddenEdge {
                from: origin.name.to_owned(),
                from_layer: origin.layer,
                to: dependency.name.clone(),
                to_layer: target,
            })
        }
        None if is_forbidden_external(origin.layer, &dependency.name) => Some(Violation::ForbiddenExternal {
            from: origin.name.to_owned(),
            layer: origin.layer,
            dependency: dependency.name.clone(),
        }),
        _ => None,
    }
}

fn is_allowed(from: Layer, to: Layer, is_dev: bool) -> bool {
    let is_test_support = is_dev && to == Layer::TestSupport;
    is_test_support || lookup(ALLOWED, from).is_some_and(|allowed| allowed.contains(&to))
}

fn is_binary_adapter(origin: &Origin<'_>, dependency: &str) -> bool {
    origin.layer == Layer::Binary && BINARY_ADAPTERS.contains(&(origin.name, dependency))
}

/// An adapter only its own executable may use.
fn is_reserved(dependency: &str) -> bool {
    BINARY_ADAPTERS.iter().any(|(_, adapter)| *adapter == dependency)
}

fn is_forbidden_external(layer: Layer, dependency: &str) -> bool {
    lookup(FORBIDDEN_EXTERNAL, layer).is_some_and(|forbidden| forbidden.contains(&dependency))
}

fn lookup<T: Copy>(table: &[(Layer, T)], layer: Layer) -> Option<T> {
    table
        .iter()
        .find(|(key, _)| *key == layer)
        .map(|(_, value)| *value)
}

fn classify(package: &Package) -> Option<Layer> {
    if is_in_binary_dir(&package.manifest_path) {
        return Some(Layer::Binary);
    }
    let name = package.name.as_str();
    let named = NAMED.iter().find(|(known, _)| *known == name);
    let prefixed = || PREFIXED.iter().find(|(prefix, _)| name.starts_with(prefix));
    named.or_else(prefixed).map(|(_, layer)| *layer)
}

fn is_in_binary_dir(manifest_path: &Path) -> bool {
    manifest_path
        .parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .is_some_and(|directory| BINARY_DIRS.iter().any(|binary| directory == *binary))
}
