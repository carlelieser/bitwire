//! Host bindings generated from the checked-in `wit/` package, the one
//! copy of the WIT; WASI comes from `wasmtime-wasi`, built from the same
//! release.

wasmtime::component::bindgen!({
    path: "../../wit",
    world: "bitwire:plugin/resolver-plugin",
    imports: { default: async | trappable },
    exports: { default: async },
    with: {
        "wasi": wasmtime_wasi::p2::bindings,
    },
});
