//! Parameters and results of the `queue.*` methods and the `queue.changed`
//! event (F-3.1).

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use super::commands::Edge;

/// A queue as clients see it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueView {
    /// ULID.
    pub id: String,
    pub name: String,
    /// Jobs it runs at once.
    pub max_active: u16,
    /// Folder for jobs added without one; absent uses `storage.default_dir`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    pub is_paused: bool,
    /// The default queue, which cannot be removed.
    pub is_default: bool,
    /// Bytes per second its jobs download at most together; absent is
    /// unlimited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_limit: Option<u64>,
}

/// `queue.list` and `queue.move`: the default queue first, then the others
/// in the order `queue.move` gave them; a new queue goes last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueueListResult {
    pub queues: Vec<QueueView>,
}

/// `queue.create`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueCreateParams {
    /// 1 to 64 characters, unlike any other queue's name.
    pub name: String,
    /// 1 to 32.
    pub max_active: u16,
    /// Absolute folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    /// 1,000 to 100,000,000,000 bytes per second; absent is unlimited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_limit: Option<u64>,
}

/// `queue.update`: absent fields stay as they are.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueUpdateParams {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_active: Option<u16>,
    /// An absolute folder, or `null` to use `storage.default_dir`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub directory: Option<Option<String>>,
    /// 1,000 to 100,000,000,000 bytes per second, or `null` for unlimited.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(extend("x-clearable" = true))]
    pub download_limit: Option<Option<u64>>,
}

/// `queue.remove`, `queue.pause`, `queue.resume`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueueIdParams {
    pub id: String,
}

/// `queue.move`: puts a queue other than the default one first or last of
/// the user queues, or just before another of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueueMoveParams {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Edge>,
    /// Queue id; not with `to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
}

/// The `queue.changed` notification; `queue` is absent once it is removed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueueChangedEvent {
    pub seq: u64,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<QueueView>,
}

/// Tells a field given as `null` from one left out.
pub(super) fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_folder_clears_it_and_a_missing_one_keeps_it() {
        let parse = |text| serde_json::from_str::<QueueUpdateParams>(text).expect("parses");
        assert_eq!(parse(r#"{"id":"q","directory":null}"#).directory, Some(None));
        assert_eq!(parse(r#"{"id":"q"}"#).directory, None);
        let folder = parse(r#"{"id":"q","directory":"/n"}"#).directory;
        assert_eq!(folder, Some(Some("/n".to_owned())));
    }
}
