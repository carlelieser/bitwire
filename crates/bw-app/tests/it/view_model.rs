//! T1 (ADR-0013): the view against an independent recompute, over a fixed
//! range of seeds, with every step kind hit.

use std::collections::HashMap;

use crate::support::view_model::Model;

/// The seeds run; a reviewer runs a disjoint range by changing it.
const SEEDS: std::ops::Range<u64> = 0..300;
const STEPS: usize = 60;
const AT_LEAST: u64 = 20;

const KINDS: [&str; 27] = [
    "add",
    "remove",
    "rename",
    "state",
    "size",
    "reorder",
    "progress",
    "burst",
    "refresh twice",
    "query",
    "same live query",
    "same stored query",
    "window",
    "reset",
    "flood",
    "oversized batch",
    "live freeze",
    "unknown at freeze",
    "tie at freeze",
    "arrival",
    "descending arrival",
    "changed in window",
    "entered",
    "window with a change pending",
    "window brings rows in",
    "zero size at freeze",
    "nothing left at freeze",
];

#[test]
fn view_equals_its_recompute_after_every_step() {
    let mut seen = HashMap::<String, u64>::new();
    for seed in SEEDS {
        let mut model = Model::new(seed);
        for _ in 0..STEPS {
            model.step();
        }
        for (what, count) in model.seen {
            *seen.entry(what).or_default() += count;
        }
    }
    for what in KINDS {
        let count = seen.get(what).copied().unwrap_or(0);
        assert!(count >= AT_LEAST, "{what} happened {count} times: {seen:?}");
    }
    println!("coverage over seeds {SEEDS:?}: {seen:?}");
}
