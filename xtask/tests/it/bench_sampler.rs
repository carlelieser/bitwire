//! The sampler on the process it runs in.

use xtask::measure::sampler;

#[test]
fn the_sampler_reads_its_own_process() {
    let pid = std::process::id();
    let before = sampler::read(pid).expect("read this process");
    let busy = (0..50_000_000_u64).fold(0_u64, |sum, step| sum.wrapping_add(step.wrapping_mul(step)));
    std::hint::black_box(busy);
    let after = sampler::read(pid).expect("read this process again");

    assert!(before.rss > 0, "{before:?}");
    assert!(after.cpu > before.cpu, "{before:?} then {after:?}");
    assert!(after.written >= before.written, "{before:?} then {after:?}");
}

#[test]
fn the_sampler_names_the_filesystem_of_a_folder() {
    let folder = tempfile::tempdir().expect("temp dir");

    let name = sampler::filesystem(folder.path()).expect("statfs");

    assert!(!name.is_empty());
    assert!(!name.starts_with("0x"), "an unknown filesystem: {name}");
}
