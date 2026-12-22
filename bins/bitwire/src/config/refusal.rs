//! Wording an engine refusal of a settings change from its typed data:
//! the kind, `data.field`, `data.path`, `data.rule`, and `data.locked`.
//! The engine's message is the reason only.

use bw_core::api::settings::{KindRefusal, SettingLayer, SettingLocked};
use bw_core::api::{ErrorData, ErrorKind, RpcError};
use bw_core::limit_rules::LimitRule;
use bw_rpc_client::ClientError;

use crate::connect::Session;
use crate::exit;
use crate::failure::Failure;

/// The longest value quoted back; a longer one, such as a list of
/// categories, is left out.
const MAX_QUOTED: usize = 40;

/// A value that is not of its setting's kind or that the engine refuses.
pub fn invalid(key: &str, text: &str, reason: &str) -> Failure {
    let message = if text.len() <= MAX_QUOTED && !text.contains(['[', '{']) {
        format!("invalid value '{text}' for {key}")
    } else {
        format!("invalid value for {key}")
    };
    Failure::new(exit::USAGE, message).hint(reason)
}

/// What text of the wrong kind should be.
pub fn of_kind(refusal: KindRefusal) -> &'static str {
    match refusal {
        KindRefusal::NotAWholeNumber => "expected a whole number",
        KindRefusal::NotASwitch => "expected true or false",
        KindRefusal::NotJson => "expected JSON",
    }
}

pub async fn of_change(error: ClientError, (key, text): (&str, &str), client: &mut Session) -> Failure {
    let ClientError::Rpc(rpc) = &error else {
        return error.into();
    };
    let data = data_of(rpc);
    if let Some(locked) = data.as_ref().and_then(|data| data.locked.as_ref()) {
        return locked_failure(locked, client).await;
    }
    match data {
        Some(data) if is_refused_value(&data) => invalid(key, text, &reason(&data, &rpc.message)),
        _ => error.into(),
    }
}

pub async fn of_reset(error: ClientError, client: &mut Session) -> Failure {
    let locked = match &error {
        ClientError::Rpc(rpc) => data_of(rpc).and_then(|data| data.locked),
        _ => None,
    };
    match locked {
        Some(locked) => locked_failure(&locked, client).await,
        None => error.into(),
    }
}

fn data_of(rpc: &RpcError) -> Option<ErrorData> {
    serde_json::from_value(rpc.data.clone()).ok()
}

fn is_refused_value(data: &ErrorData) -> bool {
    matches!(data.kind, ErrorKind::InvalidInput | ErrorKind::InvalidParams)
}

/// What a refused value should be, from the rule it broke or where in the
/// value it is; else the engine's reason.
fn reason(data: &ErrorData, message: &str) -> String {
    match (&data.rule, &data.path) {
        (Some(LimitRule::OutOfRange { min, max }), _) => {
            format!("expected from {min} to {max} bytes per second, such as 5MB")
        }
        (Some(LimitRule::TooManyPresets { max }), _) => format!("expected at most {max} speeds"),
        (Some(LimitRule::NotARate), _) => {
            "expected a size per second such as 5MB or 500KB, or unlimited".to_owned()
        }
        (None, Some(path)) => format!("{path}: {message}"),
        (None, None) => message.to_owned(),
    }
}

/// Who fixed the key, which the refusal names by layer; the origin comes
/// from the settings in effect.
async fn locked_failure(locked: &SettingLocked, client: &mut Session) -> Failure {
    let view = match client.settings_get().await {
        Ok(view) => view,
        Err(error) => return error.into(),
    };
    let origin = view
        .sources
        .get(&locked.key)
        .and_then(|source| source.origin.clone())
        .unwrap_or_else(|| locked.key.clone());
    let (who, fix) = match locked.layer {
        SettingLayer::Policy => (
            format!("the managed policy {origin}"),
            "ask your administrator to change the policy.",
        ),
        SettingLayer::Environment => (
            format!("the environment variable {origin}"),
            "start the engine without it to change this setting.",
        ),
        _ => (
            format!("the engine's {origin} flag"),
            "start the engine without it to change this setting.",
        ),
    };
    Failure::new(exit::FAILURE, format!("{} is fixed by {who}", locked.key)).hint(fix)
}
