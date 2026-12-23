//! The code limits a component is read against before it is validated or
//! compiled (PLUGINS §3): each refuses with `code-too-large`, a component
//! at every limit passes them, and the check comes before validation, so
//! an oversized component costs no validator time.

use bw_plugin_host::package::PackageErrorKind;
use bw_plugin_host::package::code::{
    CodeSize, MAX_CODE_BYTES, MAX_FUNCTION_BYTES, MAX_FUNCTIONS, MAX_LOCALS,
};

use crate::support::{self, RESOLVER_MANIFEST, bwx};

const AT_LIMITS: CodeSize = CodeSize {
    functions: MAX_FUNCTIONS,
    largest_function: MAX_FUNCTION_BYTES,
    most_locals: MAX_LOCALS,
    code_bytes: MAX_CODE_BYTES,
};

fn refused(size: CodeSize) -> Option<PackageErrorKind> {
    size.check().err().map(|error| error.kind)
}

#[test]
fn code_at_every_limit_passes_and_one_past_any_is_refused() {
    let past = [
        CodeSize {
            functions: MAX_FUNCTIONS + 1,
            ..AT_LIMITS
        },
        CodeSize {
            largest_function: MAX_FUNCTION_BYTES + 1,
            ..AT_LIMITS
        },
        CodeSize {
            most_locals: MAX_LOCALS + 1,
            ..AT_LIMITS
        },
        CodeSize {
            code_bytes: MAX_CODE_BYTES + 1,
            ..AT_LIMITS
        },
    ];

    assert_eq!(refused(AT_LIMITS), None);
    for size in past {
        assert_eq!(refused(size), Some(PackageErrorKind::CodeTooLarge), "{size:?}");
    }
}

/// A component whose one core module defines `functions` functions, the
/// last of which declares `locals` locals.
fn component(functions: u32, locals: u32) -> Vec<u8> {
    let mut module = String::from("(component (core module");
    for _ in 1..functions {
        module.push_str(" (func)");
    }
    module.push_str(&format!(" (func (local {})))) ", "i32 ".repeat(locals as usize)));
    wat::parse_str(&module).expect("component text parses")
}

#[test]
fn a_component_s_functions_and_locals_are_counted() {
    let size = CodeSize::of(&component(3, 5)).expect("reads");

    assert_eq!((size.functions, size.most_locals), (3, 5));
}

#[test]
fn too_much_code_is_refused_before_the_component_is_validated() {
    // Past the function limit, and invalid besides: its first function
    // returns nothing where it declares an `i32`.
    let text = format!(
        "(component (core module (func (result i32)){}))",
        " (func)".repeat(MAX_FUNCTIONS as usize)
    );
    let wasm = wat::parse_str(&text).expect("component text parses");
    let archive = bwx(&[
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &wasm),
    ]);

    let error = support::read(&archive).expect_err("refused");

    assert_eq!(error.kind, PackageErrorKind::CodeTooLarge, "{}", error.reason);
}
