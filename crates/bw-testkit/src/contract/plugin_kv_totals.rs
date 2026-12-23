//! `PluginStatePort::kv_bytes`: the running total a store keeps with each
//! write equals the sum an independent model recomputes from its rows,
//! after a seeded run of writes, refused writes, deletes, and expiry
//! across two plugins.

use std::collections::BTreeMap;

use bw_core::ports::{KvEntry, KvSet, PluginStatePort, kv_row_bytes};
use bw_core::time::Timestamp;

use super::plugins::{NOW, held, id, key, put, record};

const PLUGINS: [&str; 2] = ["dev.contract.total-a", "dev.contract.total-b"];
const KEYS: [&str; 5] = ["a", "b", "c", "dd", "eee"];
const STEPS: usize = 400;
/// The quota a write is held to: around a few rows, so writes are refused.
const QUOTA: u64 = 400;

/// xorshift64*, from a fixed seed, so a failure reproduces from its step.
struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let next = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d);
        usize::try_from(next % u64::try_from(bound).expect("bound fits")).expect("index fits")
    }
}

/// A plugin's rows as the port must hold them: value length and expiry.
type Rows = BTreeMap<String, (usize, Option<Timestamp>)>;

/// The port's rules, written apart from either store.
#[derive(Default)]
struct Model {
    stores: BTreeMap<usize, Rows>,
}

impl Model {
    fn total(&self, plugin: usize) -> u64 {
        let rows = self.stores.get(&plugin).into_iter().flatten();
        rows.map(|(key, (value, _))| kv_row_bytes(key.len(), *value))
            .sum()
    }

    fn set(&mut self, plugin: usize, entry: &KvEntry, now: Timestamp) -> KvSet {
        let rows = self.stores.entry(plugin).or_default();
        rows.retain(|_, (_, expires_at)| expires_at.is_none_or(|at| at > now));
        let name = &entry.key.key;
        let replaced = rows
            .get(name)
            .map_or(0, |(value, _)| kv_row_bytes(name.len(), *value));
        let written = self.total(plugin) - replaced + kv_row_bytes(name.len(), entry.value.len());
        if written > QUOTA {
            return KvSet::QuotaExceeded;
        }
        let rows = self.stores.entry(plugin).or_default();
        rows.insert(name.clone(), (entry.value.len(), entry.expires_at));
        KvSet::Stored
    }
}

async fn step(state: &dyn PluginStatePort, model: &mut Model, rng: &mut Rng) {
    let plugin = rng.below(PLUGINS.len());
    let name = KEYS[rng.below(KEYS.len())];
    let now = Timestamp(NOW.0 + i64::try_from(rng.below(STEPS)).expect("small"));
    if rng.below(5) == 0 {
        state
            .kv_delete(&key(PLUGINS[plugin], name))
            .await
            .expect("delete");
        model.stores.entry(plugin).or_default().remove(name);
        return;
    }
    let expires_at =
        (rng.below(3) == 0).then(|| Timestamp(now.0 + 1 + i64::try_from(rng.below(4)).expect("small")));
    let entry = KvEntry {
        key: key(PLUGINS[plugin], name),
        value: vec![7; rng.below(120)],
        expires_at,
    };
    let expected = model.set(plugin, &entry, now);
    let answered = state.kv_set(held(entry, QUOTA, now)).await.expect("set");
    assert_eq!(answered, expected, "write of {name} at {now:?}");
}

pub(super) async fn run(state: &dyn PluginStatePort) {
    for plugin in PLUGINS {
        put(state, record(plugin), Some(b"p")).await;
    }
    let mut model = Model::default();
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for index in 0..STEPS {
        step(state, &mut model, &mut rng).await;
        for (plugin, name) in PLUGINS.iter().enumerate() {
            let total = state.kv_bytes(&id(name)).await.expect("total");
            assert_eq!(total, model.total(plugin), "{name} after step {index}");
        }
    }
    for plugin in PLUGINS {
        state.delete_plugin(&id(plugin)).await.expect("delete");
        assert_eq!(state.kv_bytes(&id(plugin)).await.expect("total"), 0);
    }
}
