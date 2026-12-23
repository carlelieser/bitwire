//! `bw_kept_options(stored, written)`: the options JSON a job write
//! stores. The keys this version reads come from `written` alone, so one
//! it no longer sets goes; any other key of `stored` stays, so a newer
//! version's options outlive a save by this one.

use rusqlite::Connection;
use rusqlite::functions::{Context, FunctionFlags};
use serde_json::{Map, Value};

/// Every key `codec::encode_options` writes.
const KNOWN: [&str; 10] = [
    "directory",
    "maxConnections",
    "downloadLimit",
    "conflict",
    "fileReplaced",
    "seedRatio",
    "seedTime",
    "uploadLimit",
    "sequential",
    "seeding",
];

pub fn register(connection: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    connection.create_scalar_function("bw_kept_options", 2, flags, kept)
}

fn kept(context: &mut Context<'_>) -> rusqlite::Result<String> {
    let stored: Option<String> = context.get(0)?;
    let written: String = context.get(1)?;
    let Some(Value::Object(mut options)) = serde_json::from_str::<Value>(&written).ok() else {
        return Ok(written);
    };
    for (key, value) in unknown(stored.as_deref()) {
        options.entry(key).or_insert(value);
    }
    Ok(Value::Object(options).to_string())
}

/// The keys of `stored` this version does not read; none when it is not
/// a JSON object.
fn unknown(stored: Option<&str>) -> Map<String, Value> {
    let parsed = stored.and_then(|text| serde_json::from_str::<Value>(text).ok());
    let Some(Value::Object(mut options)) = parsed else {
        return Map::new();
    };
    options.retain(|key, _| !KNOWN.contains(&key.as_str()));
    options
}
