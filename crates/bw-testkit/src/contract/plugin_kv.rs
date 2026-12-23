//! `PluginStatePort` key-value stores: values read back, keys list by
//! prefix in byte order, expired keys read as absent and count for
//! nothing, and the quota, which counts each row's key, value, and fixed
//! overhead, refuses a write without storing it. Another plugin's rows
//! are in the store throughout, so a count or a delete that reaches past
//! its plugin fails.

use bw_core::ports::{KV_ROW_OVERHEAD_BYTES, KvKey, KvSet, PluginStatePort, StateErrorKind};
use bw_core::time::Timestamp;

use super::plugins::{NOW, entry, held, id, key, put, record, write};

const PLUGIN: &str = "dev.contract.kv";
const OTHER: &str = "dev.contract.kv-other";

pub(super) async fn run(state: &dyn PluginStatePort) {
    put(state, record(PLUGIN), Some(b"p")).await;
    put(state, record(OTHER), Some(b"p")).await;
    values_read_back_and_stay_apart(state).await;
    keys_list_by_prefix(state).await;
    expired_keys_are_absent(state).await;
    the_quota_holds(state).await;
    expired_keys_free_quota(state).await;
    a_refused_write_still_drops_expired_keys(state).await;
    let unknown = state.kv_set(write("dev.contract.none", "k", b"v")).await;
    let kind = unknown.map_err(|error| error.kind);
    assert_eq!(
        kind,
        Err(StateErrorKind::MissingParent),
        "an unknown plugin has no store"
    );
    state.delete_plugin(&id(PLUGIN)).await.expect("delete");
    state.delete_plugin(&id(OTHER)).await.expect("delete");
}

async fn set(state: &dyn PluginStatePort, write: bw_core::ports::KvWrite) -> KvSet {
    state
        .kv_set(write)
        .await
        .unwrap_or_else(|error| panic!("set failed: {error}"))
}

async fn get(state: &dyn PluginStatePort, key: &KvKey, now: Timestamp) -> Option<Vec<u8>> {
    state.kv_get(key, now).await.expect("get")
}

async fn values_read_back_and_stay_apart(state: &dyn PluginStatePort) {
    let now = NOW;
    assert_eq!(
        set(state, write(PLUGIN, "token", &[0, 255, 7])).await,
        KvSet::Stored
    );
    assert_eq!(
        get(state, &key(PLUGIN, "token"), now).await,
        Some(vec![0, 255, 7])
    );
    assert_eq!(
        get(state, &key(OTHER, "token"), now).await,
        None,
        "stores are per plugin"
    );
    set(state, write(PLUGIN, "token", b"again")).await;
    assert_eq!(
        get(state, &key(PLUGIN, "token"), now).await,
        Some(b"again".to_vec()),
        "last write wins"
    );
    set(state, write(OTHER, "token", b"theirs")).await;
    state.kv_delete(&key(PLUGIN, "token")).await.expect("delete");
    assert_eq!(
        get(state, &key(PLUGIN, "token"), now).await,
        None,
        "a deleted key is absent"
    );
    assert_eq!(
        get(state, &key(OTHER, "token"), now).await,
        Some(b"theirs".to_vec()),
        "a delete leaves another plugin's key of the same name"
    );
    state.kv_delete(&key(OTHER, "token")).await.expect("delete");
    state
        .kv_delete(&key(PLUGIN, "token"))
        .await
        .expect("deleting twice is fine");
}

async fn keys_list_by_prefix(state: &dyn PluginStatePort) {
    let now = NOW;
    for name in ["feed/b", "feed/a", "feed%", "other", "feed/é"] {
        set(state, write(PLUGIN, name, b"1")).await;
    }
    set(state, write(OTHER, "feed/z", b"1")).await;
    let keys = state.kv_keys(&key(PLUGIN, "feed/"), now).await.expect("keys");
    assert_eq!(
        keys,
        vec!["feed/a", "feed/b", "feed/é"],
        "by prefix, in byte order"
    );
    let literal = state.kv_keys(&key(PLUGIN, "feed%"), now).await.expect("keys");
    assert_eq!(literal, vec!["feed%"], "a prefix is not a pattern");
    let every = state.kv_keys(&key(PLUGIN, ""), now).await.expect("keys");
    assert_eq!(every.len(), 5);
    for name in every {
        state.kv_delete(&key(PLUGIN, &name)).await.expect("delete");
    }
    state.kv_delete(&key(OTHER, "feed/z")).await.expect("delete");
}

async fn expired_keys_are_absent(state: &dyn PluginStatePort) {
    let mut expiring = entry(PLUGIN, "seen", b"1");
    expiring.expires_at = Some(Timestamp(NOW.0 + 60));
    let now = NOW;
    set(state, held(expiring, 1 << 20, NOW)).await;
    assert_eq!(
        get(state, &key(PLUGIN, "seen"), Timestamp(now.0 + 59)).await,
        Some(b"1".to_vec())
    );
    assert_eq!(
        get(state, &key(PLUGIN, "seen"), Timestamp(now.0 + 60)).await,
        None,
        "expired at its instant"
    );
    let keys = state
        .kv_keys(&key(PLUGIN, ""), Timestamp(now.0 + 60))
        .await
        .expect("keys");
    assert!(keys.is_empty(), "expired keys are not listed");
    state.kv_delete(&key(PLUGIN, "seen")).await.expect("delete");
}

/// Fills the other plugin's store well past every quota below.
async fn seed_other(state: &dyn PluginStatePort) {
    set(state, write(OTHER, "z", &[9; 2000])).await;
}

async fn unseed_other(state: &dyn PluginStatePort) {
    state.kv_delete(&key(OTHER, "z")).await.expect("delete");
}

/// A row of a one-byte key and `value` bytes, as the quota counts it.
fn row(value: u64) -> u64 {
    1 + value + KV_ROW_OVERHEAD_BYTES
}

async fn the_quota_holds(state: &dyn PluginStatePort) {
    seed_other(state).await;
    let first = held(entry(PLUGIN, "a", &[1; 40]), 200, NOW);
    assert_eq!(set(state, first).await, KvSet::Stored, "105 of 200 bytes");
    let second = || held(entry(PLUGIN, "b", &[2; 60]), 200, NOW);
    assert_eq!(
        set(state, second()).await,
        KvSet::QuotaExceeded,
        "230 of 200 bytes"
    );
    assert_eq!(
        get(state, &key(PLUGIN, "b"), NOW).await,
        None,
        "a refused write stores nothing"
    );
    let same_size = held(entry(PLUGIN, "a", &[5; 40]), row(40), NOW);
    assert_eq!(
        set(state, same_size).await,
        KvSet::Stored,
        "a full store can rewrite its own key"
    );
    set(state, held(entry(PLUGIN, "a", &[3; 10]), 200, NOW)).await;
    assert_eq!(
        set(state, second()).await,
        KvSet::Stored,
        "a replaced value frees its bytes"
    );
    for name in ["a", "b"] {
        state.kv_delete(&key(PLUGIN, name)).await.expect("delete");
    }
    let empty = || entry(PLUGIN, "e", b"");
    assert_eq!(
        set(state, held(empty(), row(0) - 1, NOW)).await,
        KvSet::QuotaExceeded,
        "an empty value still counts its row"
    );
    assert_eq!(set(state, held(empty(), row(0), NOW)).await, KvSet::Stored);
    state.kv_delete(&key(PLUGIN, "e")).await.expect("delete");
    unseed_other(state).await;
}

async fn expired_keys_free_quota(state: &dyn PluginStatePort) {
    seed_other(state).await;
    set(state, held(entry(PLUGIN, "f", &[1; 71]), 1 << 20, NOW)).await;
    let mut expiring = entry(PLUGIN, "c", &[4; 20]);
    expiring.expires_at = Some(Timestamp(NOW.0 + 1));
    set(state, held(expiring, 1 << 20, NOW)).await;
    let later = held(
        entry(PLUGIN, "d", &[5; 25]),
        row(71) + row(25),
        Timestamp(NOW.0 + 1),
    );
    assert_eq!(
        set(state, later).await,
        KvSet::Stored,
        "expired keys count for nothing"
    );
    for name in ["c", "d", "f"] {
        state.kv_delete(&key(PLUGIN, name)).await.expect("delete");
    }
    unseed_other(state).await;
}

async fn a_refused_write_still_drops_expired_keys(state: &dyn PluginStatePort) {
    let mut expiring = entry(PLUGIN, "g", b"1");
    expiring.expires_at = Some(Timestamp(NOW.0 + 1));
    set(state, held(expiring, 1 << 20, NOW)).await;
    let refused = held(entry(PLUGIN, "h", b"1"), 0, Timestamp(NOW.0 + 1));
    assert_eq!(set(state, refused).await, KvSet::QuotaExceeded);
    assert_eq!(
        get(state, &key(PLUGIN, "g"), NOW).await,
        None,
        "the expired key was removed, so it reads as absent even before its expiry"
    );
}
