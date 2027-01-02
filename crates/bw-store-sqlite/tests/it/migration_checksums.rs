//! Pinned SHA-256 of each merged migration's file bytes (issue #300).
//! A new migration adds its row in its own PR; editing a merged file
//! fails here instead of only at run time.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const PINNED: &[(u32, &str)] = &[
    (
        1,
        "449514d2cff7d725bc6601e4d459966faa8cfc09b5a28b1f20c0d41dde5b0c1b",
    ),
    (
        2,
        "1cee78f5be8660aecde6de5135cc98af3203c3a11c0aefa8a2448f27c89262be",
    ),
    (
        3,
        "3e68a96df2b65fa7ab9757542b6f4f8770523c7f633079b0ac6f05a6fccf0629",
    ),
    (
        4,
        "785d1734f2913e30e99322ee6e376b968e06b71c7c7bdd01b86c5b7780ae9bad",
    ),
    (
        5,
        "408522d128ec48547f179b48bbc15e726787f16453cd5ceaca0041507c632101",
    ),
    (
        6,
        "b7472752dd225bbd74b8dd77f2dc87d710093978f9af838dc1059789645dc34c",
    ),
    (
        7,
        "73f0f01551db69e34ff1451c86865ab7d908b3223c664ba20d7b63a22145d190",
    ),
    (
        8,
        "5249ab70df93c266c059e73b92fbe10534538d4ac3eb4f2dbf6dd12fd81aa0b4",
    ),
    (
        9,
        "33142f75a0c6f1182e645286c3d5100e1ce2e2332a2f8059ba31cefe3edd348c",
    ),
    (
        10,
        "d77805753f398c0a81a097460fb7e05a0e6a2fb8a0456af20b3a7701c4e3056b",
    ),
    (
        11,
        "80ba1f26cd753ec8ebaf1ba43b444ae1c8c4a549e518ac5b5e479532d08fbb67",
    ),
    (
        12,
        "2929085ac5e8930e82f4fcef838a1df323ea68c29337ef1745d12ac5229ef7d1",
    ),
    (
        13,
        "dd79a93ee1497de7dc6c6647da16599ed742e4fd5b09b4d1857c447f178df81d",
    ),
    (
        14,
        "6c4397fc7e8cf03fdcdb5d74571de5cae677933f0398f1e0420619f0f777c846",
    ),
    (
        15,
        "2933bb35eb79986da1414a1397fb7661b72927a7ac91a6ba311134c9958f34f2",
    ),
    (
        16,
        "5de87dd34a1c8b71dc4ec201879a403427d341b8f1f7abf467a69a64872947a8",
    ),
    (
        17,
        "e6ea0472ced0a41780e72b76ddd2261d0681cf2e2adbc6e4f420f176955aed13",
    ),
    (
        18,
        "e83fa36aa983d2644cf6cef452a5141af3190ba4da8472e5a9d2cece67240d8d",
    ),
    (
        19,
        "3df226b6b4f67f3920c063c745bfa9d1d3779948ac03a4010fed3ac130f2f659",
    ),
    (
        20,
        "78679ab76b8554a9a81b78dfbd85341ddf61a465a74116c92e71368d0873efb5",
    ),
    (
        21,
        "f76d1a3e21b5fad961bac679588033ea8246f2c77fb08c5a59021faf7a626a90",
    ),
    (
        22,
        "5527e7e8c7f331d253c7795ca772cceb7655daeadf3d017657355f32fe9de8e9",
    ),
    (
        23,
        "00b4328eb4af8075b1761e307492d58911d8521be834ddf21e06706ff4d2a0a8",
    ),
    (
        24,
        "078b9a95eba24c063e605e7312678eb36612165aeb98cb67774e50dc95a44684",
    ),
    (
        25,
        "1a3fb076feac008449cbfc12e0cd7c640ff244af96412020c98c4667527cf8e2",
    ),
    (
        26,
        "70500c65306e002a5d062fc930776adcd44399f8bf5e8fef7e92295337184e52",
    ),
    (
        27,
        "326977a7008340229ad2f37287f448fb19fdcfa83e5a5f3128f038ec1b79f003",
    ),
    (
        28,
        "0352d7e7a736f60ae71fdbfde5eb13496f4e85e00c050584621fe85dda14ab96",
    ),
    (
        29,
        "126f095f8e03f09411864cfc5b592b96ee09e305318ca1bf79ecffdaf752e5e4",
    ),
    (
        30,
        "f151b614278bb151882208ea1825d718775a81c1b6352e51db21836c469e7553",
    ),
    (
        31,
        "8b4d3dfa773aab0156dff39b99dee876fca21f3b4d9b5893da60d0f6d9bbaf13",
    ),
    (
        32,
        "6d88f859bde2d3a6d706f0207b7f5e03d7f7a153ae882e8254c0b8080c0c7a0a",
    ),
];

fn version_of(file_name: &str) -> Option<u32> {
    let digits = file_name.strip_prefix('V')?.split("__").next()?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

#[test]
fn merged_migrations_match_their_pinned_checksums() {
    let dir: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut actual: BTreeMap<u32, (PathBuf, String)> = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).expect("read migrations directory") {
        let path = entry.expect("migration directory entry").path();
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !file_name.ends_with(".sql") {
            continue;
        }
        let version = version_of(file_name)
            .unwrap_or_else(|| panic!("migration file {file_name} does not start with V<version>"));
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|error| panic!("reading migration {file_name} failed: {error}"));
        assert!(
            actual
                .insert(version, (path.clone(), sha256_hex(&bytes)))
                .is_none(),
            "duplicate migration version {version}"
        );
    }

    let pinned_versions: Vec<u32> = PINNED.iter().map(|(version, _)| *version).collect();
    let actual_versions: Vec<u32> = actual.keys().copied().collect();
    assert_eq!(
        pinned_versions, actual_versions,
        "migration set differs from the pinned table; add a row for each new migration"
    );

    let mut mismatches = Vec::new();
    for (version, expected) in PINNED {
        let (_, hash) = &actual[version];
        if hash != expected {
            mismatches.push(format!("V{version}: expected {expected}, got {hash}"));
        }
    }
    assert!(
        mismatches.is_empty(),
        "merged migration changed: {}",
        mismatches.join("; ")
    );
}
