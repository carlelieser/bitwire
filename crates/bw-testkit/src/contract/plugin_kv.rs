//! `PluginStatePort` key-value stores: values read back, keys list by
//! prefix in byte order, expired keys read as absent and count for
//! nothing, and the quota refuses a write without changing the store.

use bw_core::ports::{KvSet, PluginStatePort, StateErrorKind};
use bw_core::time::Timestamp;

use super::plugins::{id, key, put, record, write};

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

async fn get(state: &dyn PluginStatePort, plugin: &str, name: &str, now: Timestamp) -> Option<Vec<u8>> {
    state.kv_get(&key(plugin, name), now).await.expect("get")
}

async fn values_read_back_and_stay_apart(state: &dyn PluginStatePort) {
    let now = write(PLUGIN, "", b"").now;
    assert_eq!(
        set(state, write(PLUGIN, "token", &[0, 255, 7])).await,
        KvSet::Stored
    );
    assert_eq!(get(state, PLUGIN, "token", now).await, Some(vec![0, 255, 7]));
    assert_eq!(
        get(state, OTHER, "token", now).await,
        None,
        "stores are per plugin"
    );
    set(state, write(PLUGIN, "token", b"again")).await;
    assert_eq!(
        get(state, PLUGIN, "token", now).await,
        Some(b"again".to_vec()),
        "last write wins"
    );
    state.kv_delete(&key(PLUGIN, "token")).await.expect("delete");
    assert_eq!(
        get(state, PLUGIN, "token", now).await,
        None,
        "a deleted key is absent"
    );
    state
        .kv_delete(&key(PLUGIN, "token"))
        .await
        .expect("deleting twice is fine");
}

async fn keys_list_by_prefix(state: &dyn PluginStatePort) {
    let now = write(PLUGIN, "", b"").now;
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
    let mut expiring = write(PLUGIN, "seen", b"1");
    expiring.expires_at = Some(Timestamp(expiring.now.0 + 60));
    let now = expiring.now;
    set(state, expiring).await;
    assert_eq!(
        get(state, PLUGIN, "seen", Timestamp(now.0 + 59)).await,
        Some(b"1".to_vec())
    );
    assert_eq!(
        get(state, PLUGIN, "seen", Timestamp(now.0 + 60)).await,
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

async fn the_quota_holds(state: &dyn PluginStatePort) {
    let mut first = write(PLUGIN, "a", &[1; 40]);
    first.quota = 100;
    assert_eq!(set(state, first.clone()).await, KvSet::Stored, "41 of 100 bytes");
    let mut second = write(PLUGIN, "b", &[2; 60]);
    second.quota = 100;
    assert_eq!(
        set(state, second.clone()).await,
        KvSet::QuotaExceeded,
        "102 of 100 bytes"
    );
    assert_eq!(
        get(state, PLUGIN, "b", first.now).await,
        None,
        "a refused write stores nothing"
    );
    let mut same_size = write(PLUGIN, "a", &[5; 40]);
    same_size.quota = 41;
    assert_eq!(
        set(state, same_size).await,
        KvSet::Stored,
        "a full store can rewrite its own key"
    );
    let mut smaller = write(PLUGIN, "a", &[3; 10]);
    smaller.quota = 100;
    set(state, smaller).await;
    assert_eq!(
        set(state, second.clone()).await,
        KvSet::Stored,
        "a replaced value frees its bytes"
    );
    for name in ["a", "b"] {
        state.kv_delete(&key(PLUGIN, name)).await.expect("delete");
    }
}

async fn expired_keys_free_quota(state: &dyn PluginStatePort) {
    let mut filler = write(PLUGIN, "f", &[1; 71]);
    filler.quota = 100;
    let now = filler.now;
    set(state, filler).await;
    let mut expiring = write(PLUGIN, "c", &[4; 20]);
    expiring.quota = 200;
    expiring.expires_at = Some(Timestamp(now.0 + 1));
    set(state, expiring).await;
    let mut later = write(PLUGIN, "d", &[5; 25]);
    later.quota = 100;
    later.now = Timestamp(now.0 + 1);
    assert_eq!(
        set(state, later).await,
        KvSet::Stored,
        "expired keys count for nothing"
    );
    for name in ["c", "d", "f"] {
        state.kv_delete(&key(PLUGIN, name)).await.expect("delete");
    }
}
