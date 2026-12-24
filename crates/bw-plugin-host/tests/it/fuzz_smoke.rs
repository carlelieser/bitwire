//! Runs the plugin host's fuzz targets on their seeds plus deterministic
//! mutations (`bw_testkit::fuzz_smoke`).

use bw_plugin_host::fuzz::TARGETS;
use bw_testkit::fuzz_smoke;

#[test]
fn every_target_survives_its_seeds_and_mutations() {
    fuzz_smoke::run(TARGETS, &fuzz_smoke::seeds_root(env!("CARGO_MANIFEST_DIR")));
}

#[test]
fn plugin_package_survives_every_committed_seed() {
    let dir = fuzz_smoke::seeds_root(env!("CARGO_MANIFEST_DIR")).join("plugin_package");
    let mut fed = 0_usize;
    for entry in std::fs::read_dir(&dir).expect("plugin_package seeds folder") {
        let seed = std::fs::read(entry.expect("seed entry").path()).expect("read seed");
        bw_plugin_host::fuzz::package(&seed);
        fed += 1;
    }
    assert!(fed > 0, "no plugin_package seed was fed from {}", dir.display());
}
