//! The checked-in `wit/` is the one copy of the WIT.

wasmtime::component::bindgen!({
    path: "../../wit",
    world: "bitwire:plugin/resolver-plugin",
    imports: { default: async | trappable },
    exports: { default: async },
    with: {
        "wasi": wasmtime_wasi::p2::bindings,
    },
});
