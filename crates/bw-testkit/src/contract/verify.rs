//! `VerifyPort`: every advertised algorithm hashes deterministically
//! however the input is split, and unknown algorithms are refused.

use bw_core::checksum::{Algorithm, Digest};
use bw_core::ports::{VerifyError, VerifyPort};

const INPUT: &[u8] = b"The quick brown fox jumps over the lazy dog";

pub async fn run(verifier: &dyn VerifyPort) {
    assert!(
        !verifier.algorithms().is_empty(),
        "verifier advertises no algorithms"
    );
    for algorithm in verifier.algorithms() {
        hashing_ignores_how_input_is_split(verifier, algorithm).await;
        different_inputs_give_different_digests(verifier, algorithm).await;
    }
    refuses_unknown_algorithms(verifier).await;
}

async fn digest(verifier: &dyn VerifyPort, algorithm: &Algorithm, parts: &[&[u8]]) -> Digest {
    let hasher = verifier.hasher(algorithm).await;
    let mut hasher = hasher.unwrap_or_else(|error| panic!("advertised {algorithm} but: {error}"));
    for part in parts {
        hasher.update(part);
    }
    hasher.finish()
}

async fn hashing_ignores_how_input_is_split(verifier: &dyn VerifyPort, algorithm: &Algorithm) {
    let whole = digest(verifier, algorithm, &[INPUT]).await;
    let (head, tail) = INPUT.split_at(7);
    let split = digest(verifier, algorithm, &[head, &[], tail]).await;
    assert_eq!(whole, split, "{algorithm} digest depends on how input is split");
    if let Some(len) = algorithm.digest_len() {
        assert_eq!(
            whole.as_bytes().len(),
            len,
            "{algorithm} digest has the wrong length"
        );
    }
}

async fn different_inputs_give_different_digests(verifier: &dyn VerifyPort, algorithm: &Algorithm) {
    let original = digest(verifier, algorithm, &[INPUT]).await;
    let changed = digest(verifier, algorithm, &[&INPUT[1..]]).await;
    assert_ne!(original, changed, "{algorithm} ignores its input");
}

async fn refuses_unknown_algorithms(verifier: &dyn VerifyPort) {
    let unknown = Algorithm::from_name("bitwire-contract-unknown");
    let result = verifier.hasher(&unknown).await.map(|_| ());
    assert!(
        matches!(result, Err(VerifyError::UnsupportedAlgorithm(_))),
        "unknown algorithm gave {result:?}, expected UnsupportedAlgorithm"
    );
}
