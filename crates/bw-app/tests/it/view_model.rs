//! T1 (ADR-0013): the view against an independent recompute, over a fixed
//! range of seeds, with every step kind and select op and target hit.

use crate::support::view_model::Model;

/// The seeds run; a reviewer runs a disjoint range by changing it.
const SEEDS: std::ops::Range<u64> = 0..300;
const STEPS: usize = 60;

const STEP_KINDS: [&str; 17] = [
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
    "leave selected",
    "deselect outside",
    "range across outside",
    "reset",
];
const OPS: [&str; 4] = ["Set", "Add", "Remove", "Toggle"];
const TARGETS: [&str; 4] = ["ids", "range", "all", "none"];

#[test]
fn view_equals_its_recompute_after_every_step() {
    let mut seen = std::collections::HashMap::<String, u64>::new();
    for seed in SEEDS {
        let mut model = Model::new(seed);
        for _ in 0..STEPS {
            model.step();
        }
        for (what, count) in model.seen {
            *seen.entry(what).or_default() += count;
        }
    }
    let selects = OPS.iter().flat_map(|op| TARGETS.iter().map(move |target| format!("select {op} {target}")));
    for what in STEP_KINDS.iter().map(|kind| (*kind).to_owned()).chain(selects) {
        let count = seen.get(&what).copied().unwrap_or(0);
        assert!(count >= 20, "{what} happened {count} times: {seen:?}");
    }
}
