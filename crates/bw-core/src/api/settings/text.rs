//! How a setting is written as text, where every value is text: a
//! variable, a `--set` flag, or the `bitwire config` command (ARCHITECTURE §12.4).

use serde_json::Value;

/// How a setting's value is written as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKind {
    Number,
    Switch,
    Text,
    /// Comma-separated; empty text is the empty list.
    List,
    /// A list of tables, which text can only write as JSON.
    Json,
}

/// Every setting key, in the order `settings.get` lists them, with how it
/// is written as text.
pub const SETTING_KINDS: &[(&str, SettingKind)] = &[
    ("connections.per_job", SettingKind::Number),
    ("connections.per_host", SettingKind::Number),
    ("connections.global", SettingKind::Number),
    ("connections.min_segment", SettingKind::Text),
    ("connections.read_timeout", SettingKind::Text),
    ("connections.stall_after", SettingKind::Text),
    ("retry.max_attempts", SettingKind::Number),
    ("retry.base", SettingKind::Text),
    ("retry.cap", SettingKind::Text),
    ("retry.max_after", SettingKind::Text),
    ("resume.on_remote_change", SettingKind::Text),
    ("storage.preallocate", SettingKind::Text),
    ("storage.conflict", SettingKind::Text),
    ("storage.default_dir", SettingKind::Text),
    ("storage.sort_by_category", SettingKind::Switch),
    ("categories.builtin", SettingKind::Json),
    ("categories.user", SettingKind::Json),
    ("checksum.sidecar_discovery", SettingKind::Switch),
    ("history.retention", SettingKind::Text),
    ("clipboard.enabled", SettingKind::Switch),
    ("clipboard.extensions", SettingKind::List),
    ("update.check", SettingKind::Switch),
    ("update.channel", SettingKind::Text),
    ("telemetry.crash_reports", SettingKind::Switch),
    ("tls.insecure_hosts", SettingKind::List),
    ("proxy.mode", SettingKind::Text),
    ("proxy.manual.type", SettingKind::Text),
    ("proxy.manual.host", SettingKind::Text),
    ("proxy.manual.port", SettingKind::Number),
    ("proxy.remote_dns", SettingKind::Switch),
    ("proxy.manual.user", SettingKind::Text),
    ("proxy.bypass", SettingKind::List),
    ("limits.download", SettingKind::Text),
    ("limits.presets", SettingKind::List),
    ("engine.idle_exit", SettingKind::Text),
    ("plugins.allow_sideload", SettingKind::Switch),
    ("welcome.version", SettingKind::Number),
];

/// The key `settings.get` leaves out when there is no download limit.
pub const ABSENT_WHEN_UNLIMITED: &str = "limits.download";

/// The keys without a default: `settings.get` leaves each out while it has
/// no value, and never writes it as `null`.
pub const KEYS_WITHOUT_DEFAULT: [&str; 4] = [
    ABSENT_WHEN_UNLIMITED,
    "proxy.manual.host",
    "proxy.manual.port",
    "proxy.manual.user",
];

/// Keys `settings.get` shows that are derived, not set: `settings.patch`
/// refuses them.
pub const READ_ONLY_KEYS: [&str; 2] = ["proxy.manual.passwordSaved", "proxy.passwordRemoved"];

/// How `key` is written, or none when it is not a setting.
pub fn kind_of(key: &str) -> Option<SettingKind> {
    SETTING_KINDS
        .iter()
        .find_map(|(name, kind)| (*name == key).then_some(*kind))
}

/// Why text is not a value of its setting's kind; each client words it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindRefusal {
    NotAWholeNumber,
    NotASwitch,
    NotJson,
}

impl SettingKind {
    /// The value `text` writes, or why it is not of this kind. The engine
    /// still checks the value against the setting's own rules.
    pub fn value_of(self, text: &str) -> Result<Value, KindRefusal> {
        match self {
            Self::Number => text
                .parse::<u64>()
                .map(Value::from)
                .map_err(|_| KindRefusal::NotAWholeNumber),
            Self::Switch => text
                .parse::<bool>()
                .map(Value::Bool)
                .map_err(|_| KindRefusal::NotASwitch),
            Self::Text => Ok(Value::String(text.to_owned())),
            Self::List => Ok(list(text)),
            Self::Json => serde_json::from_str(text).map_err(|_| KindRefusal::NotJson),
        }
    }
}

/// `a, b` as `["a", "b"]`; blank text is the empty list.
fn list(text: &str) -> Value {
    if text.trim().is_empty() {
        return Value::Array(Vec::new());
    }
    text.split(',').map(|item| Value::from(item.trim())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_reads_its_text() {
        assert_eq!(SettingKind::Number.value_of("12"), Ok(Value::from(12)));
        assert_eq!(
            SettingKind::Number.value_of("-1"),
            Err(KindRefusal::NotAWholeNumber)
        );
        assert_eq!(SettingKind::Switch.value_of("true"), Ok(Value::Bool(true)));
        assert_eq!(SettingKind::Switch.value_of("yes"), Err(KindRefusal::NotASwitch));
        assert_eq!(
            SettingKind::List.value_of("a, b"),
            Ok(serde_json::json!(["a", "b"]))
        );
        assert_eq!(SettingKind::List.value_of(" "), Ok(serde_json::json!([])));
        assert_eq!(SettingKind::Json.value_of("[1]"), Ok(serde_json::json!([1])));
        assert_eq!(SettingKind::Json.value_of("["), Err(KindRefusal::NotJson));
    }

    #[test]
    fn a_key_is_found_by_its_name() {
        assert_eq!(kind_of("limits.presets"), Some(SettingKind::List));
        assert_eq!(kind_of("limits.nope"), None);
    }
}
