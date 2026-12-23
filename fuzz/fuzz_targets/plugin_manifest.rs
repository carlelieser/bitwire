#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| bw_plugin_host::fuzz::manifest(data));
