use bw_adapter_http::fuzz::TARGETS;
use bw_testkit::fuzz_smoke;

#[test]
fn every_target_survives_its_seeds_and_mutations() {
    fuzz_smoke::run(TARGETS, &fuzz_smoke::seeds_root(env!("CARGO_MANIFEST_DIR")));
}
