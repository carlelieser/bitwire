//! A closed table, so a key it leaves out is shown only as changed, never
//! by its value.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Diagnosed {
    Value,
    Count,
    /// A path or free text: only that it changed.
    ChangedOnly,
    Never,
}

pub const SETTING_DIAGNOSTICS: &[(&str, Diagnosed)] = &[
    ("connections.per_job", Diagnosed::Value),
    ("connections.per_host", Diagnosed::Value),
    ("connections.global", Diagnosed::Value),
    ("connections.min_segment", Diagnosed::Value),
    ("connections.read_timeout", Diagnosed::Value),
    ("connections.stall_after", Diagnosed::Value),
    ("retry.max_attempts", Diagnosed::Value),
    ("retry.base", Diagnosed::Value),
    ("retry.cap", Diagnosed::Value),
    ("retry.max_after", Diagnosed::Value),
    ("resume.on_remote_change", Diagnosed::Value),
    ("storage.preallocate", Diagnosed::Value),
    ("storage.conflict", Diagnosed::Value),
    ("storage.default_dir", Diagnosed::ChangedOnly),
    ("storage.sort_by_category", Diagnosed::Value),
    ("categories.builtin", Diagnosed::Count),
    ("categories.user", Diagnosed::Count),
    ("checksum.sidecar_discovery", Diagnosed::Value),
    ("history.retention", Diagnosed::Value),
    ("clipboard.enabled", Diagnosed::Value),
    ("clipboard.extensions", Diagnosed::Count),
    ("update.check", Diagnosed::Value),
    ("update.channel", Diagnosed::Value),
    ("telemetry.crash_reports", Diagnosed::Value),
    ("tls.insecure_hosts", Diagnosed::Count),
    ("proxy.mode", Diagnosed::Value),
    ("proxy.manual.type", Diagnosed::Value),
    ("proxy.manual.host", Diagnosed::ChangedOnly),
    ("proxy.manual.port", Diagnosed::Value),
    ("proxy.remote_dns", Diagnosed::Value),
    ("proxy.manual.user", Diagnosed::ChangedOnly),
    ("proxy.bypass", Diagnosed::Count),
    ("limits.download", Diagnosed::Value),
    ("limits.presets", Diagnosed::Count),
    ("engine.idle_exit", Diagnosed::Value),
    ("plugins.allow_sideload", Diagnosed::Value),
    ("welcome.version", Diagnosed::Value),
    ("capture.min_size", Diagnosed::Value),
    ("capture.site_rules", Diagnosed::Count),
    ("experimental.torrent_dht", Diagnosed::Value),
    ("capture.dialog", Diagnosed::Value),
];

pub fn diagnosed(key: &str) -> Diagnosed {
    let entry = SETTING_DIAGNOSTICS.iter().find(|(name, _)| *name == key);
    entry.map_or(Diagnosed::ChangedOnly, |(_, shown)| *shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_the_table_does_not_name_is_shown_only_as_changed() {
        assert_eq!(diagnosed("proxy.manual.password"), Diagnosed::ChangedOnly);
        assert_eq!(diagnosed("connections.per_job"), Diagnosed::Value);
    }
}
