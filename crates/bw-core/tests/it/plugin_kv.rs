//! A key-value write or listing is checked against the limits of PLUGINS
//! §3.2 as it is made, so no store sees one past them.

use bw_core::ports::{
    KV_ROW_OVERHEAD_BYTES, KvEntry, KvKey, KvLimit, KvListing, KvWrite, MAX_KV_KEY_BYTES, MAX_KV_LISTED_KEYS,
    MAX_KV_VALUE_BYTES,
};
use bw_core::time::Timestamp;

fn write(key_bytes: usize, value_bytes: usize) -> Result<KvWrite, KvLimit> {
    let entry = KvEntry {
        key: KvKey {
            plugin: "dev.example.kv".parse().expect("id"),
            key: "k".repeat(key_bytes),
        },
        value: vec![0; value_bytes],
        expires_at: None,
    };
    KvWrite::new(entry, 1 << 20, Timestamp(0))
}

#[test]
fn keys_and_values_are_held_to_their_limits() {
    assert!(write(MAX_KV_KEY_BYTES, MAX_KV_VALUE_BYTES).is_ok());
    assert_eq!(write(MAX_KV_KEY_BYTES + 1, 0), Err(KvLimit::KeyTooLong));
    assert_eq!(write(1, MAX_KV_VALUE_BYTES + 1), Err(KvLimit::ValueTooLarge));
}

#[test]
fn a_row_counts_its_key_value_and_overhead() {
    let row = write(3, 10).expect("within limits").row_bytes();
    assert_eq!(row, 13 + KV_ROW_OVERHEAD_BYTES);
    assert_eq!(KV_ROW_OVERHEAD_BYTES, 64, "PLUGINS §3.2 states 64 bytes");
}

fn listing(prefix_bytes: usize, limit: u32) -> Result<KvListing, KvLimit> {
    let prefix = KvKey {
        plugin: "dev.example.kv".parse().expect("id"),
        key: "k".repeat(prefix_bytes),
    };
    KvListing::new(prefix, None, limit)
}

#[test]
fn a_listing_is_held_to_1_to_1000_keys_and_a_key_s_length() {
    assert!(listing(MAX_KV_KEY_BYTES, 1).is_ok());
    assert!(listing(0, MAX_KV_LISTED_KEYS).is_ok());
    assert_eq!(listing(0, 0), Err(KvLimit::ListingLimit));
    assert_eq!(listing(0, MAX_KV_LISTED_KEYS + 1), Err(KvLimit::ListingLimit));
    assert_eq!(listing(MAX_KV_KEY_BYTES + 1, 1), Err(KvLimit::KeyTooLong));
    assert_eq!(MAX_KV_LISTED_KEYS, 1_000, "PLUGINS §3.2 states 1,000 keys");
}
