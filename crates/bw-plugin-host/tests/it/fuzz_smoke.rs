//! Runs the plugin host's fuzz targets on their seeds plus deterministic
//! mutations (`bw_testkit::fuzz_smoke`).

use bw_plugin_host::fuzz::TARGETS;
use bw_testkit::fuzz_smoke;

#[test]
fn every_target_survives_its_seeds_and_mutations() {
    fuzz_smoke::run(TARGETS, &fuzz_smoke::seeds_root(env!("CARGO_MANIFEST_DIR")));
}
