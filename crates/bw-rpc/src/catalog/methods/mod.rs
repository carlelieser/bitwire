//! The methods themselves, in the order the OpenRPC document lists them.

use super::{Method, method};
use bw_core::api::Scope;

mod jobs;
mod setup;

pub const METHODS: [Method; 38] = concat(jobs::ENGINE_AND_JOBS, setup::SETUP);

/// `first` followed by `then`, as one array of `N` methods.
const fn concat<const A: usize, const B: usize, const N: usize>(
    first: [Method; A],
    then: [Method; B],
) -> [Method; N] {
    assert!(A + B == N, "the lengths add up");
    let mut all = [method("", "", Scope::Read); N];
    let mut index = 0;
    while index < A {
        all[index] = first[index];
        index += 1;
    }
    while index < N {
        all[index] = then[index - A];
        index += 1;
    }
    all
}
