//! Runs fuzz targets on their seeds plus deterministic mutations, on stable
//! Rust, so every CI platform exercises them on every commit. Real fuzzing
//! runs with `cargo xtask fuzz` (nightly, libFuzzer).

use std::path::{Path, PathBuf};

/// Generated inputs per target.
pub const ROUNDS: usize = 20_000;

/// A fuzz target: takes arbitrary bytes, panics on a broken property.
pub type Target = fn(&[u8]);

/// The seeds folder, `fuzz/seeds`, from a crate's manifest directory.
pub fn seeds_root(manifest_dir: &str) -> PathBuf {
    Path::new(manifest_dir).join("../../fuzz/seeds")
}

/// Runs each target on its seeds in `seeds_root/<name>` and [`ROUNDS`]
/// mutations of them; panics naming the target, round, and input that broke.
pub fn run(targets: &[(&str, Target)], seeds_root: &Path) {
    for (name, target) in targets {
        let seeds = seeds(seeds_root, name);
        assert!(!seeds.is_empty(), "{name} has no seeds");
        seeds.iter().for_each(|seed| target(seed));
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for round in 0..ROUNDS {
            let input = mutate(&mut rng, &seeds);
            let outcome = std::panic::catch_unwind(|| target(&input));
            assert!(outcome.is_ok(), "{name} failed at round {round} on {input:?}");
        }
    }
}

fn seeds(root: &Path, target: &str) -> Vec<Vec<u8>> {
    let dir = root.join(target);
    let entries = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("seeds for {target} at {}: {error}", dir.display()));
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.expect("seed entry").path()).collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read(path).expect("read seed"))
        .collect()
}

/// xorshift64*: deterministic, so a failure reproduces from its round number.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound.max(1)).expect("bound fits")).expect("index fits")
    }

    fn byte(&mut self) -> u8 {
        self.next().to_le_bytes()[0]
    }
}

/// A seed with a few random edits, or fresh random bytes.
fn mutate(rng: &mut Rng, seeds: &[Vec<u8>]) -> Vec<u8> {
    if rng.below(4) == 0 {
        return (0..rng.below(64)).map(|_| rng.byte()).collect();
    }
    let mut input = seeds[rng.below(seeds.len())].clone();
    for _ in 0..=rng.below(4) {
        let at = rng.below(input.len() + 1);
        match rng.below(3) {
            0 if at < input.len() => input[at] = rng.byte(),
            1 if at < input.len() => {
                input.remove(at);
            }
            _ => input.insert(at, rng.byte()),
        }
    }
    input
}
