//! A torrent job's own options and where it is with seeding, kept in the
//! job's options JSON beside its other options, so the jobs table needs
//! no column for them: `"seedRatio"` (thousandths, `null` for none),
//! `"seedTime"` (milliseconds, `null` for none), `"uploadLimit"`,
//! `"sequential"`, and `"seeding"`, each only when set. A ratio limit is at
//! most [`Ratio::MAX`]: a larger one is stored as that, and a larger one
//! read back is damaged.

use std::time::Duration;

use bw_core::ports::JobRecord;
use bw_core::torrent::{Ratio, SeedLimit, Seeding, SwarmOptions};
use serde_json::{Map, Value};

use crate::option_keys as key;

pub fn encode(options: &mut Map<String, Value>, job: &JobRecord) {
    let swarm = &job.swarm;
    let ratio = encode_limit(swarm.seed_ratio, |ratio| {
        Value::from(ratio.min(Ratio::MAX).thousandths())
    });
    let time = encode_limit(swarm.seed_time, |time| Value::from(millis(time)));
    let entries = [
        (key::SEED_RATIO, ratio),
        (key::SEED_TIME, time),
        (key::UPLOAD_LIMIT, swarm.upload_limit.map(Value::from)),
        (key::SEQUENTIAL, swarm.is_sequential.then_some(Value::Bool(true))),
        (key::SEEDING, job.seeding.map(|seeding| to_value(&seeding))),
    ];
    for (key, value) in entries {
        if let Some(value) = value {
            options.insert(key.to_owned(), value);
        }
    }
}

/// The options from stored JSON; `None` when it is damaged.
pub fn decode_swarm(text: &str) -> Option<SwarmOptions> {
    let options: Value = serde_json::from_str(text).ok()?;
    let ratio = decode_limit(&options, key::SEED_RATIO, |value| {
        let ratio = Ratio::from_thousandths(u32::try_from(value.as_u64()?).ok()?);
        (ratio <= Ratio::MAX).then_some(ratio)
    })?;
    let time = decode_limit(&options, key::SEED_TIME, |value| {
        value.as_u64().map(Duration::from_millis)
    })?;
    let upload_limit = match options.get(key::UPLOAD_LIMIT) {
        None => None,
        Some(value) => Some(value.as_u64()?),
    };
    let is_sequential = match options.get(key::SEQUENTIAL) {
        None => false,
        Some(value) => value.as_bool()?,
    };
    Some(SwarmOptions {
        seed_ratio: ratio,
        seed_time: time,
        upload_limit,
        is_sequential,
    })
}

/// Where the job is with seeding; `None` when the JSON is damaged.
pub fn decode_seeding(text: &str) -> Option<Option<Seeding>> {
    let options: Value = serde_json::from_str(text).ok()?;
    match options.get(key::SEEDING) {
        None => Some(None),
        Some(value) => serde_json::from_value(value.clone()).ok().map(Some),
    }
}

fn encode_limit<T>(limit: SeedLimit<T>, encode: impl FnOnce(T) -> Value) -> Option<Value> {
    match limit {
        SeedLimit::Default => None,
        SeedLimit::Unlimited => Some(Value::Null),
        SeedLimit::At(value) => Some(encode(value)),
    }
}

/// The limit under `key`: absent is the setting's, `null` none; `None`
/// when the value is not one `decode` reads.
fn decode_limit<T>(
    options: &Value,
    key: &str,
    decode: impl FnOnce(&Value) -> Option<T>,
) -> Option<SeedLimit<T>> {
    match options.get(key) {
        None => Some(SeedLimit::Default),
        Some(Value::Null) => Some(SeedLimit::Unlimited),
        Some(value) => decode(value).map(SeedLimit::At),
    }
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

fn to_value(seeding: &Seeding) -> Value {
    serde_json::to_value(seeding).expect("seeding serializes")
}
