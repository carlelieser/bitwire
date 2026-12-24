//! What `plugin.wasm` exports, read without compiling it: the host only
//! accepts a component within the code limits ([`super::code`]) whose
//! exports cover `lifecycle` and every manifest extension (PLUGINS §6).

use wasmparser::{Parser, Payload, Validator, WasmFeatures};

use super::code::CodeSize;
use super::error::{PackageError, PackageErrorKind};
use crate::manifest::Manifest;
use crate::wit::{API_VERSION, PACKAGE};

/// Checks the component's code size, validates it, and returns its
/// top-level export names.
pub(crate) fn exports(wasm: &[u8]) -> Result<Vec<String>, PackageError> {
    if !Parser::is_component(wasm) {
        let reason = "plugin.wasm is not a WebAssembly component";
        return Err(PackageError::new(PackageErrorKind::NotComponent, reason));
    }
    let invalid = |error: wasmparser::BinaryReaderError| {
        PackageError::new(
            PackageErrorKind::InvalidComponent,
            format!("plugin.wasm: {}", error.message()),
        )
    };
    CodeSize::of(wasm).map_err(invalid)?.check()?;
    Validator::new_with_features(WasmFeatures::default())
        .validate_all(wasm)
        .map_err(invalid)?;
    let mut names = Vec::new();
    let mut depth = 0_usize;
    for payload in Parser::new(0).parse_all(wasm) {
        match payload.map_err(invalid)? {
            Payload::Version { .. } => depth += 1,
            Payload::End(_) => depth = depth.saturating_sub(1),
            Payload::ComponentExportSection(section) if depth == 1 => {
                for export in section {
                    names.push(export.map_err(invalid)?.name.full_name().into_owned());
                }
            }
            _ => {}
        }
    }
    Ok(names)
}

/// The exported interface name of `interface` at this host's version.
pub(crate) fn interface_name(interface: &str) -> String {
    format!("{PACKAGE}/{interface}@{API_VERSION}")
}

/// Refuses a component that lacks `lifecycle` or an extension's interface.
pub(crate) fn check_covers(manifest: &Manifest, names: &[String]) -> Result<(), PackageError> {
    let kinds = manifest.extensions.iter().map(|extension| extension.kind.name());
    for interface in std::iter::once("lifecycle").chain(kinds) {
        let name = interface_name(interface);
        if !names.contains(&name) {
            let reason = format!("plugin.wasm does not export {name}");
            return Err(PackageError::new(PackageErrorKind::MissingExport, reason));
        }
    }
    Ok(())
}
