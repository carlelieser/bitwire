//! A managed policy file that is not TOML (A-150): every form of the
//! refusal names the file, the line and column, and the parser's kind of
//! fault, never the bad line or one beside it, which can hold a proxy's
//! credentials or hosts.

use std::path::Path;
use std::sync::Arc;

use bw_core::exit::Refusal;
use bw_core::location::{Surroundings, locate};
use bw_core::own_path::{Home, OwnLine};
use bw_engine::{Engine, EngineConfig, StartError, TomlPolicy};

use super::assert_private;
use super::stage::SENTINEL;

/// An engine whose home is `home`, under the policy file `policy`, which
/// is outside it as a system's is.
fn config_in(home: &Path, policy: &Path) -> EngineConfig {
    let location = locate(&Surroundings::default(), Some(&home.join("data"))).expect("a location");
    let policy = Arc::new(TomlPolicy::new(policy.to_path_buf()));
    let mut config =
        EngineConfig::for_home(location, Home::new(Some(home.to_path_buf()))).with_policy(policy);
    config.download_dir = home.join("downloads");
    config
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_file_that_is_not_toml_is_named_by_line_and_column_never_quoted() {
    let root = tempfile::tempdir().expect("a folder");
    let home = root.path().join("h0me-of-al");
    std::fs::create_dir_all(&home).expect("home");
    let policy = root.path().join("policy.toml");
    let text = format!(
        "[proxy]\nurl = \"http://al:{SENTINEL}@{SENTINEL}.example\" {SENTINEL}\nhost = \"{SENTINEL}.example\"\n"
    );
    std::fs::write(&policy, text).expect("policy.toml");

    let error = Engine::start(config_in(&home, &policy))
        .await
        .err()
        .expect("the policy is refused");

    assert!(matches!(error, StartError::Policy(_)), "{error:?}");
    let refused = error.refused();
    assert_eq!(refused.kind, Some(Refusal::InvalidPolicy));
    let at = format!("{}: line 2, column ", policy.display());
    let named = [
        error.to_string(),
        error.terminal().to_string(),
        refused.reason.clone(),
    ];
    for line in &named {
        assert!(line.contains(&at), "{line}");
    }
    let lines = [named.to_vec(), vec![format!("{error:?}"), refused.line()]].concat();
    assert_private(&lines, &home);
}
