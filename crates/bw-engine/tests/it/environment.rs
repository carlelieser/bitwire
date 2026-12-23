//! The variables an engine keeps for its `BITWIRE_*` settings layer.

use std::path::PathBuf;

use bw_engine::EngineConfig;

#[test]
fn only_the_settings_variables_of_the_process_are_kept() {
    let others = std::env::vars_os().filter(|(name, _)| !name.to_string_lossy().starts_with("BITWIRE_"));
    assert!(others.count() > 0, "the test process has other variables");

    let config = EngineConfig::for_data_dir(PathBuf::from("/nowhere"));

    let kept: Vec<&str> = config.environment.iter().map(|(name, _)| name.as_str()).collect();
    assert!(kept.iter().all(|name| name.starts_with("BITWIRE_")), "{kept:?}");
}

#[test]
fn debug_names_the_variables_without_their_values() {
    let mut config = EngineConfig::for_data_dir(PathBuf::from("/nowhere"));
    config.environment = vec![("BITWIRE_RETRY_BASE".to_owned(), "a-value-to-hide".into())];

    let shown = format!("{config:?}");

    assert!(shown.contains("BITWIRE_RETRY_BASE"), "{shown}");
    assert!(!shown.contains("a-value-to-hide"), "{shown}");
}
