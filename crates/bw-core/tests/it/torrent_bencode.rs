//! Bencode: every value round-trips byte for byte, and every form with a
//! second spelling, or past a bound, is refused where it starts.

use bw_core::torrent::bencode::{DecodeErrorKind, DecodeLimits, Value, decode, encode};
use bw_core::torrent::limits;
use proptest::prelude::*;

const LIMITS: DecodeLimits = DecodeLimits {
    max_depth: 8,
    max_values: 1_000,
};

fn refusal(input: &[u8]) -> (DecodeErrorKind, usize) {
    let error = decode(input, LIMITS).expect_err("refused");
    (error.kind, error.offset)
}

#[test]
fn decodes_each_kind_and_keeps_where_a_dictionary_lies() {
    let input = b"d1:ai-42e1:bl3:xyze1:cd0:0:ee";
    let Value::Dict(root) = decode(input, LIMITS).expect("decodes") else {
        panic!("not a dictionary");
    };
    assert_eq!(root.integer("a"), Some(-42));
    assert_eq!(root.list("b"), Some(&[Value::Bytes(b"xyz")][..]));
    let inner = root.dict("c").expect("inner dictionary");
    assert_eq!(&input[inner.span()], b"d0:0:e");
    assert_eq!(root.span(), 0..input.len());
}

#[test]
fn refuses_numbers_with_a_second_spelling() {
    assert_eq!(refusal(b"i03e"), (DecodeErrorKind::InvalidInteger, 1));
    assert_eq!(refusal(b"i-0e"), (DecodeErrorKind::InvalidInteger, 1));
    assert_eq!(refusal(b"ie"), (DecodeErrorKind::InvalidInteger, 1));
    assert_eq!(refusal(b"i+1e"), (DecodeErrorKind::InvalidInteger, 1));
    assert_eq!(
        refusal(b"i9223372036854775808e"),
        (DecodeErrorKind::InvalidInteger, 1)
    );
    assert_eq!(refusal(b"01:a"), (DecodeErrorKind::InvalidLength, 0));
}

#[test]
fn refuses_what_runs_past_the_input_or_follows_it() {
    assert_eq!(refusal(b"5:abc"), (DecodeErrorKind::UnexpectedEnd, 0));
    assert_eq!(
        refusal(b"99999999999999999999:"),
        (DecodeErrorKind::InvalidLength, 0)
    );
    assert_eq!(refusal(b"l1:a"), (DecodeErrorKind::UnexpectedEnd, 4));
    assert_eq!(refusal(b"i1ei2e"), (DecodeErrorKind::TrailingData, 3));
    assert_eq!(refusal(b"x"), (DecodeErrorKind::UnexpectedByte, 0));
    assert_eq!(refusal(b""), (DecodeErrorKind::UnexpectedEnd, 0));
}

#[test]
fn refuses_a_repeated_key_in_or_out_of_order() {
    assert_eq!(refusal(b"d1:ai1e1:ai2ee").0, DecodeErrorKind::DuplicateKey);
    assert_eq!(refusal(b"d1:bi1e1:ai2e1:bi3ee").0, DecodeErrorKind::DuplicateKey);
    assert!(
        decode(b"d1:bi1e1:ai2ee", LIMITS).is_ok(),
        "out of order but unique"
    );
    assert_eq!(refusal(b"di1ei2ee").0, DecodeErrorKind::KeyNotBytes);
}

#[test]
fn refuses_nesting_and_value_counts_past_the_limits() {
    let deep = format!("{}{}", "l".repeat(9), "e".repeat(9));
    assert_eq!(refusal(deep.as_bytes()), (DecodeErrorKind::TooDeep, 8));
    let fine = format!("{}{}", "l".repeat(8), "e".repeat(8));
    assert!(decode(fine.as_bytes(), LIMITS).is_ok());
    let many = format!("l{}e", "i1e".repeat(1_000));
    assert_eq!(refusal(many.as_bytes()).0, DecodeErrorKind::TooManyValues);
}

/// Values whose dictionaries have unique keys, in any order.
fn values() -> impl Strategy<Value = OwnedValue> {
    let leaf = prop_oneof![
        any::<i64>().prop_map(OwnedValue::Integer),
        proptest::collection::vec(any::<u8>(), 0..8).prop_map(OwnedValue::Bytes),
    ];
    leaf.prop_recursive(4, 32, 4, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..4).prop_map(OwnedValue::List),
            proptest::collection::hash_map(proptest::collection::vec(any::<u8>(), 0..4), inner, 0..4)
                .prop_map(|entries| OwnedValue::Dict(entries.into_iter().collect())),
        ]
    })
}

#[derive(Clone, Debug)]
enum OwnedValue {
    Integer(i64),
    Bytes(Vec<u8>),
    List(Vec<OwnedValue>),
    Dict(Vec<(Vec<u8>, OwnedValue)>),
}

/// The bencode of `value`, written apart from the core's encoder.
fn encoded(value: &OwnedValue) -> Vec<u8> {
    let framed = |bytes: &[u8]| [format!("{}:", bytes.len()).as_bytes(), bytes].concat();
    match value {
        OwnedValue::Integer(number) => format!("i{number}e").into_bytes(),
        OwnedValue::Bytes(bytes) => framed(bytes),
        OwnedValue::List(items) => [
            b"l".to_vec(),
            items.iter().flat_map(encoded).collect(),
            b"e".to_vec(),
        ]
        .concat(),
        OwnedValue::Dict(entries) => {
            let members = entries
                .iter()
                .flat_map(|(key, item)| [framed(key), encoded(item)].concat());
            [b"d".to_vec(), members.collect(), b"e".to_vec()].concat()
        }
    }
}

proptest! {
    #[test]
    fn every_value_round_trips_byte_for_byte(value in values()) {
        let bytes = encoded(&value);
        let decoded = decode(&bytes, LIMITS).expect("an encoded value decodes");
        prop_assert_eq!(encode(&decoded), bytes);
    }
}

/// The bytes a decoded value holds beyond itself: every list and
/// dictionary is a slice of exactly its members.
fn held(value: &Value<'_>) -> usize {
    match value {
        Value::List(items) => size_of_val::<[Value<'_>]>(items) + items.iter().map(held).sum::<usize>(),
        Value::Dict(dict) => {
            let entries = dict.entries();
            size_of_val(entries) + entries.iter().map(|(_, item)| held(item)).sum::<usize>()
        }
        _ => 0,
    }
}

#[test]
fn a_decode_holds_at_most_eighteen_bytes_per_input_byte() {
    let limits = DecodeLimits {
        max_depth: 8,
        max_values: 1_000_000,
    };
    let keys: String = (0..50_000).map(|key| format!("5:{key:05}0:")).collect();
    let worst = [
        format!("l{}e", "0:".repeat(200_000)),
        format!("l{}e", "le".repeat(200_000)),
        format!("d{keys}e"),
    ];
    for input in worst {
        let value = decode(input.as_bytes(), limits).expect("decodes");
        let held = held(&value);
        assert!(
            held <= 18 * input.len(),
            "{held} bytes held for {} input bytes",
            input.len()
        );
    }
}

#[test]
fn a_torrent_sized_run_of_empty_strings_is_refused_before_it_is_built() {
    let input = format!("l{}e", "0:".repeat(4_000_000));
    let error = decode(input.as_bytes(), limits::DECODE).expect_err("refused");
    assert_eq!(error.kind, DecodeErrorKind::TooManyValues);
}

#[test]
fn a_dictionary_knows_whether_its_keys_came_in_order() {
    let sorted = decode(b"d1:ai1e1:bi2ee", LIMITS).expect("decodes");
    let unsorted = decode(b"d1:bi1e1:ai2ee", LIMITS).expect("decodes");
    let (Value::Dict(sorted), Value::Dict(unsorted)) = (sorted, unsorted) else {
        panic!("not dictionaries");
    };
    assert!(sorted.is_sorted());
    assert!(!unsorted.is_sorted());
}

/// A torrent whose one v2 file sits `folders` folders deep. The root, its
/// info, the file tree, each folder, the file and its `""` entry each nest
/// one level.
fn v2_torrent_folders_deep(folders: usize) -> Vec<u8> {
    let mut entry = b"1:fd0:d6:lengthi1eee".to_vec();
    for _ in 0..folders {
        entry = [b"1:dd".as_slice(), &entry, b"e"].concat();
    }
    [b"d4:infod9:file treed".as_slice(), &entry, b"e4:name1:tee"].concat()
}

#[test]
fn a_v2_file_sixty_four_folders_deep_decodes() {
    let torrent = v2_torrent_folders_deep(limits::MAX_PATH_DEPTH);
    decode(&torrent, limits::DECODE).expect("within the depth bound");
}
