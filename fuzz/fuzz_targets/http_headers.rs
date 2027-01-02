#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| bw_adapter_http::fuzz::http_headers(data));
