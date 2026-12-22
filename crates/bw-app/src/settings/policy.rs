//! The managed policy as the topmost settings layer (ARCHITECTURE §12.4).

use bw_core::ports::ManagedPolicy;
use serde_json::Value;

use super::layers::{Entry, Origin, refused};
use super::values::{Key, Kind, key};
use crate::AppError;

/// One entry per key the policy names. A key that is no setting refuses
/// the start, as in `config.toml`: a policy that cannot be applied as
/// written is not run without.
pub(super) fn entries(policy: ManagedPolicy) -> Result<Vec<Entry>, AppError> {
    let origin = Origin::Policy(policy.origin);
    policy
        .values
        .into_iter()
        .map(|(name, value)| {
            let key = key(&name).ok_or_else(|| refused(&origin, &name, "is not a setting"))?;
            let value = as_kind(key, value);
            Ok(Entry {
                key,
                value,
                origin: origin.clone(),
            })
        })
        .collect()
}

/// The registry has no boolean, so a switch may be 0 or 1.
fn as_kind(key: &Key, value: Value) -> Value {
    match (key.kind, value.as_u64()) {
        (Kind::Switch, Some(0)) => Value::Bool(false),
        (Kind::Switch, Some(1)) => Value::Bool(true),
        _ => value,
    }
}
