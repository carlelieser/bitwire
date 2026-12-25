//! The daemons these tests start inherit this process's variables, and
//! `.cargo/config.toml` sets `BITWIRE_KEYCHAIN=memory` in it, so none
//! reaches the person's keychain (A-105). A run without the seam fails
//! here, before any daemon could.

#[test]
fn the_daemons_these_tests_start_keep_their_secrets_in_memory() {
    let value = std::env::var_os("BITWIRE_KEYCHAIN");

    assert_eq!(
        value.as_deref(),
        Some("memory".as_ref()),
        "set in .cargo/config.toml"
    );
}
