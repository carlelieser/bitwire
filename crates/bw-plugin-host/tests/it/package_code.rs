//! The code limits a component is read against before it is validated or
//! compiled (PLUGINS §3): each refuses with `code-too-large`, a component
//! at every limit passes them, and the check comes before validation, so
//! an oversized component costs no validator time. What is counted is
//! measured on real component text: every core module's code, nested or
//! not, its imports, and the component's canonical functions.

use bw_plugin_host::package::code::{
    CodeSize, LOWER_WEIGHT, MAX_CODE_BYTES, MAX_FUNCTION_BYTES, MAX_FUNCTIONS, MAX_LOCALS, MAX_TOTAL_LOCALS,
};
use bw_plugin_host::package::{PackageError, PackageErrorKind};

use bw_plugin_host::host::LoadError;

use crate::support::guest::Guest;
use crate::support::host::Harness;
use crate::support::{self, RESOLVER_MANIFEST, bwx};

const AT_LIMITS: CodeSize = CodeSize {
    functions: MAX_FUNCTIONS,
    largest_function: MAX_FUNCTION_BYTES,
    most_locals: MAX_LOCALS,
    total_locals: MAX_TOTAL_LOCALS,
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
            total_locals: MAX_TOTAL_LOCALS + 1,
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

/// What reading `text` as a package refuses it with.
fn read_refused(text: &str) -> PackageError {
    let wasm = wat::parse_str(text).expect("component text parses");
    let archive = bwx(&[
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &wasm),
    ]);
    support::read(&archive).expect_err("refused")
}

#[test]
fn too_much_code_is_refused_before_the_component_is_validated() {
    // Past the function limit, and invalid besides: its first function
    // returns nothing where it declares an `i32`.
    let text = format!(
        "(component (core module (func (result i32)){}))",
        " (func)".repeat(MAX_FUNCTIONS as usize)
    );

    let error = read_refused(&text);

    assert_eq!(error.kind, PackageErrorKind::CodeTooLarge, "{}", error.reason);
}

#[test]
fn the_code_of_every_module_nested_or_not_is_summed() {
    // The first body is 12 bytes (no locals, ten `nop`, `end`), the nested
    // module's 5 and 2; the code counts each with its one-byte size.
    let text = "(component (core module (func nop nop nop nop nop nop nop nop nop nop))\n \
                (component (core module (func nop nop nop) (func))))";
    let wasm = wat::parse_str(text).expect("component text parses");

    let size = CodeSize::of(&wasm).expect("reads");

    let expected = CodeSize {
        functions: 3,
        largest_function: 12,
        most_locals: 0,
        total_locals: 0,
        code_bytes: 13 + 6 + 3,
    };
    assert_eq!(size, expected);
}

#[test]
fn a_function_body_past_its_limit_is_refused() {
    let nops = " nop".repeat(MAX_FUNCTION_BYTES as usize);

    let error = read_refused(&format!("(component (core module (func{nops})))"));

    assert_eq!(error.kind, PackageErrorKind::CodeTooLarge);
    assert!(error.reason.contains("bytes in one function"), "{}", error.reason);
}

#[test]
fn core_imports_and_canonical_functions_count_as_functions() {
    // Two core imports, one `canon lower` and one `canon resource.new`.
    let text = "(component (import \"f\" (func $f)) (type $r (resource (rep i32)))\n \
                (core func $lowered (canon lower (func $f)))\n \
                (core func $new (canon resource.new $r))\n \
                (core module $m (import \"\" \"f\" (func)) (import \"\" \"g\" (func (param i32) (result i32))))\n \
                (core instance $i (export \"f\" (func $lowered)) (export \"g\" (func $new)))\n \
                (core instance (instantiate $m (with \"\" (instance $i)))))";
    let wasm = wat::parse_str(text).expect("component text parses");

    let size = CodeSize::of(&wasm).expect("reads");

    assert_eq!(size.functions, 2 + LOWER_WEIGHT + 1);
}

/// A component of no core code that lowers one import `count` times.
fn lowering(count: u32) -> String {
    let lowers = "(core func (canon lower (func $f))) ".repeat(count as usize);
    format!("(component (import \"f\" (func $f)) {lowers})")
}

#[test]
fn a_component_past_the_function_limit_only_through_lowerings_is_refused() {
    let within = MAX_FUNCTIONS / LOWER_WEIGHT;
    let wasm = wat::parse_str(lowering(within)).expect("component text parses");

    let size = CodeSize::of(&wasm).expect("reads");
    let error = read_refused(&lowering(within + 1));

    assert_eq!(size.functions, within * LOWER_WEIGHT);
    assert!(size.check().is_ok(), "{size:?}");
    assert_eq!(error.kind, PackageErrorKind::CodeTooLarge, "{}", error.reason);
}

#[test]
fn the_host_holds_a_component_to_the_code_limits_however_its_package_was_made() {
    let harness = Harness::new();
    let archive = bwx(&[
        ("bitwire-plugin.toml", RESOLVER_MANIFEST.as_bytes()),
        ("plugin.wasm", &Guest::new().build()),
    ]);
    let mut package = support::read(&archive).expect("the package reads");
    package.component = wat::parse_str(lowering(MAX_FUNCTIONS)).expect("component text parses");

    let refused = harness.host.compile(&package).err().expect("refused");

    assert!(
        matches!(&refused, LoadError::Compile(reason) if reason.contains("past the limit")),
        "{refused}"
    );
}

#[test]
fn locals_past_the_total_are_refused_though_each_function_is_within_its_own() {
    // 101 functions of 9,901 locals: 1,000,001 in all.
    let function = format!(" (func (local {}))", "i32 ".repeat(9_901));
    let text = format!("(component (core module{}))", function.repeat(101));
    let wasm = wat::parse_str(&text).expect("component text parses");

    let size = CodeSize::of(&wasm).expect("reads");
    let error = read_refused(&text);

    assert_eq!(
        (size.most_locals, size.total_locals),
        (9_901, MAX_TOTAL_LOCALS + 1)
    );
    assert_eq!(error.kind, PackageErrorKind::CodeTooLarge);
    assert!(error.reason.contains("locals in all"), "{}", error.reason);
}
