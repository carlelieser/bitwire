//! `engine.diagnostics`: the engine's part of a diagnostics file
//! (FEATURES F-7.3). Its texts are the engine's version, setting keys and
//! the values of settings that hold no person's text, plugin ids and
//! versions, and the engine's own warnings; never a job's link, name or
//! file, a path, a host, or a secret (ARCHITECTURE §12.2).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::counts::StateCount;
use crate::bounded::Bounded;

/// The most bytes of one warning in the result.
pub const MAX_WARNING_BYTES: usize = 512;

/// `engine.diagnostics`'s result. Its order follows the engine's state
/// alone, so the same state gives the same bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsResult {
    pub engine: EngineFacts,
    pub counts: DiagnosticsCounts,
    /// The settings whose value in effect differs from their default, in
    /// the order `settings.get` lists them.
    pub changed_settings: Vec<ChangedSetting>,
    /// Every installed plugin, by id.
    pub plugins: Vec<PluginFacts>,
    /// The engine's latest warnings, oldest first, each cut to 512 bytes:
    /// a host written `[host]`, the home folder `~`.
    pub warnings: Vec<Bounded<MAX_WARNING_BYTES>>,
    /// How many warnings since the engine started are older than those.
    pub warnings_dropped: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EngineFacts {
    pub version: String,
    /// The schema of the engine's database.
    pub schema_version: u32,
    /// Whole seconds since the engine started.
    pub uptime_seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsCounts {
    /// The jobs in each state that has one, in a job's life order; every
    /// job is counted, and none is named.
    pub by_state: Vec<StateCount>,
    pub queues: u64,
    /// The built-in categories and the person's.
    pub categories: u64,
}

/// A setting that differs from its default, shown as its kind allows
/// (FEATURES F-7.3). A secret is never listed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "shown", rename_all = "camelCase")]
pub enum ChangedSetting {
    /// A number, a switch, or a choice from a fixed list, with its value;
    /// a size, a duration, or a speed is a number.
    Value { key: String, value: ShownValue },
    /// A list, with how many entries it holds.
    Count { key: String, count: u64 },
    /// A path or free text: only that it changed.
    Changed { key: String },
}

/// A changed setting's value, as `settings.get` writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ShownValue {
    Number(u64),
    Switch(bool),
    /// A choice's name, or a size, a duration, or a speed as text.
    Text(String),
}

/// An installed plugin: its id, its version, and whether it is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginFacts {
    pub id: String,
    pub version: String,
    pub is_enabled: bool,
}
