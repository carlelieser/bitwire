//! Runs every fuzz target on its seeds plus deterministic mutations
//! (`bw_testkit::fuzz_smoke`).

use bw_testkit::fuzz::TARGETS;
use bw_testkit::fuzz_smoke;

#[test]
fn every_target_survives_its_seeds_and_mutations() {
    fuzz_smoke::run(TARGETS, &fuzz_smoke::seeds_root(env!("CARGO_MANIFEST_DIR")));
}
