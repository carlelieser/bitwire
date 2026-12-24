//! The Wasmtime configuration every plugin runs under (PLUGINS §5): each
//! WebAssembly feature is set here on purpose, not left to the release's
//! defaults. Threads, GC, exceptions and the component-model async
//! features are not built into this crate's Wasmtime (its cargo
//! features), so a module using them never compiles.

use wasmtime::Config;

/// The largest native stack a guest may use; deeper recursion traps.
pub const MAX_WASM_STACK: usize = 512 << 10;

pub fn config() -> Config {
    let mut config = Config::new();
    config.consume_fuel(true);
    config.epoch_interruption(true);
    config.max_wasm_stack(MAX_WASM_STACK);
    enabled(&mut config);
    disabled(&mut config);
    config
}

/// What SDK-built components use.
fn enabled(config: &mut Config) {
    // Plugins are components.
    config.wasm_component_model(true);
    // Rust and C toolchains emit these by default.
    config.wasm_multi_value(true);
    config.wasm_bulk_memory(true);
    config.wasm_extended_const(true);
    // Vector code is common in hashing and parsing.
    config.wasm_simd(true);
    // Allowed with one result on every host, so a plugin cannot tell hosts apart.
    config.wasm_relaxed_simd(true);
    config.relaxed_simd_deterministic(true);
    // A component's modules may each own a memory; the limiter sums them all.
    config.wasm_multi_memory(true);
}

/// Everything else, so no proposal arrives with a Wasmtime update.
fn disabled(config: &mut Config) {
    // 64-bit memories would index past what the memory budget was sized for.
    config.wasm_memory64(false);
    // Proposals no plugin needs; each is attack surface.
    config.wasm_tail_call(false);
    config.wasm_branch_hinting(false);
    config.wasm_custom_page_sizes(false);
    config.wasm_compact_imports(false);
    config.wasm_wide_arithmetic(false);
    config.wasm_stack_switching(false);
    config.wasm_gc(false);
    config.wasm_shared_everything_threads(false);
    // Component-model extensions beyond WASI 0.2's.
    config.wasm_component_model_error_context(false);
    config.wasm_component_model_gc(false);
    config.wasm_component_model_map(false);
    config.wasm_component_model_memory64(false);
    config.wasm_component_model_fixed_length_lists(false);
    config.wasm_component_model_implements(false);
    config.wasm_component_model_canonical_names(false);
    config.wasm_component_model_accessors(false);
}
