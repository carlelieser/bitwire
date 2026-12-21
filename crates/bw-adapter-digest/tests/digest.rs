use bw_adapter_digest::DigestVerifier;
use bw_core::checksum::{Algorithm, Digest};
use bw_core::ports::VerifyPort;
use bw_testkit::contract;

/// Published digests of `abc` (RFC 1321, FIPS 180-2, the BLAKE3 test vectors).
const ABC: [(Algorithm, &str); 5] = [
    (Algorithm::Md5, "900150983cd24fb0d6963f7d28e17f72"),
    (Algorithm::Sha1, "a9993e364706816aba3e25717850c26c9cd0d89d"),
    (
        Algorithm::Sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    ),
    (
        Algorithm::Sha512,
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
    ),
    (
        Algorithm::Blake3,
        "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85",
    ),
];

#[tokio::test]
async fn digest_verifier_meets_the_contract() {
    contract::verify::run(&DigestVerifier::default()).await;
}

#[tokio::test]
async fn every_algorithm_matches_its_published_digest() {
    let verifier = DigestVerifier::default();
    for (algorithm, expected) in ABC {
        let mut hasher = verifier.hasher(&algorithm).await.expect("built in");
        hasher.update(b"ab");
        hasher.update(b"c");

        assert_eq!(
            hasher.finish(),
            Digest::from_hex(expected).expect("hex"),
            "{algorithm}"
        );
    }
}
