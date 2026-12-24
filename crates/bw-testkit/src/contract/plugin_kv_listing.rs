//! `PluginStatePort` key listings page through a store: keys of a prefix
//! in byte order after a key, at most a limit of them and no more key
//! bytes than a reply carries, an empty page at the end. Another plugin's
//! keys sort among them throughout, so a page that reaches past its
//! plugin or its prefix fails.

use std::collections::BTreeSet;

use bw_core::ports::{KvListing, MAX_KV_LISTED_BYTES, MAX_KV_LISTED_KEYS, PluginStatePort};

use super::plugins::{NOW, id, key, put, record, write};

const PLUGIN: &str = "dev.contract.kv-list";
const OTHER: &str = "dev.contract.kv-list-other";

pub(super) async fn run(state: &dyn PluginStatePort) {
    put(state, record(PLUGIN), Some(b"p")).await;
    put(state, record(OTHER), Some(b"p")).await;
    one_byte_keys_page_through_in_order(state).await;
    a_page_stops_before_its_key_bytes_pass_the_reply_bound(state).await;
    a_page_starts_after_its_key_within_its_prefix(state).await;
    state.delete_plugin(&id(PLUGIN)).await.expect("delete");
    state.delete_plugin(&id(OTHER)).await.expect("delete");
}

async fn page(state: &dyn PluginStatePort, prefix: &str, after: Option<&str>, limit: u32) -> Vec<String> {
    let listing = KvListing::new(key(PLUGIN, prefix), after.map(str::to_owned), limit).expect("a listing");
    state.kv_keys(&listing, NOW).await.expect("keys")
}

/// Every page of `prefix` at `limit`, until the empty one.
async fn pages(state: &dyn PluginStatePort, prefix: &str, limit: u32) -> Vec<Vec<String>> {
    let mut pages = Vec::new();
    let mut after: Option<String> = None;
    loop {
        let next = page(state, prefix, after.as_deref(), limit).await;
        let Some(last) = next.last().cloned() else {
            return pages;
        };
        assert!(pages.len() < 1_000, "the pages never end");
        after = Some(last);
        pages.push(next);
    }
}

async fn one_byte_keys_page_through_in_order(state: &dyn PluginStatePort) {
    let names: Vec<String> = (0x20_u8..0x7f).map(|byte| char::from(byte).to_string()).collect();
    for name in names.iter().rev() {
        state.kv_set(write(PLUGIN, name, b"")).await.expect("stored");
        state.kv_set(write(OTHER, name, b"")).await.expect("stored");
    }

    let pages = pages(state, "", 10).await;

    let sizes: Vec<usize> = pages.iter().map(Vec::len).collect();
    assert_eq!(
        sizes,
        [10, 10, 10, 10, 10, 10, 10, 10, 10, 5],
        "at most the limit each"
    );
    let listed: Vec<String> = pages.concat();
    assert_eq!(listed, names, "every key once, in byte order");
    for name in &names {
        state.kv_delete(&key(PLUGIN, name)).await.expect("delete");
        state.kv_delete(&key(OTHER, name)).await.expect("delete");
    }
}

async fn a_page_stops_before_its_key_bytes_pass_the_reply_bound(state: &dyn PluginStatePort) {
    let names: Vec<String> = (0..300)
        .map(|index| format!("{index:03}{}", "k".repeat(253)))
        .collect();
    for name in &names {
        state.kv_set(write(PLUGIN, name, b"")).await.expect("stored");
    }

    let pages = pages(state, "", MAX_KV_LISTED_KEYS).await;

    let sizes: Vec<usize> = pages.iter().map(Vec::len).collect();
    let fit = MAX_KV_LISTED_BYTES / 256;
    assert_eq!(
        sizes,
        [fit, 300 - fit],
        "a page carries {MAX_KV_LISTED_BYTES} key bytes at most"
    );
    let unique: BTreeSet<&String> = pages.iter().flatten().collect();
    assert_eq!(unique.len(), 300, "no key twice");
    for name in &names {
        state.kv_delete(&key(PLUGIN, name)).await.expect("delete");
    }
}

async fn a_page_starts_after_its_key_within_its_prefix(state: &dyn PluginStatePort) {
    for name in [
        "a", "feed/a", "feed/b", "feed/é", "feed/éa", "feed/ê", "feed0", "z",
    ] {
        state.kv_set(write(PLUGIN, name, b"")).await.expect("stored");
    }
    state.kv_set(write(OTHER, "feed/c", b"")).await.expect("stored");

    assert_eq!(
        page(state, "feed/", Some("feed/a"), 10).await,
        ["feed/b", "feed/é", "feed/éa", "feed/ê"]
    );
    assert_eq!(
        page(state, "feed/", Some("a"), 2).await,
        ["feed/a", "feed/b"],
        "an earlier key starts at the prefix"
    );
    assert!(
        page(state, "feed/", Some("feed0"), 10).await.is_empty(),
        "a later key leaves nothing"
    );
    assert_eq!(
        page(state, "feed/é", None, 10).await,
        ["feed/é", "feed/éa"],
        "a multibyte prefix ends at its last byte"
    );
}
