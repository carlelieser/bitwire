#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| bw_testkit::torrent::fuzz::metainfo(data));
