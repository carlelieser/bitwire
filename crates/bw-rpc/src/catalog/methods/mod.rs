use super::{Method, method};
use bw_core::api::Scope;

mod capture;
mod jobs;
mod setup;

pub const METHODS: [Method; 43] = concat(
    concat::<22, 16, 38>(jobs::ENGINE_AND_JOBS, setup::SETUP),
    capture::CAPTURE,
);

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
