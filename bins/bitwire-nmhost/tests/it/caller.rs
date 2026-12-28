//! The caller the browser starts the host with is checked first.

use std::ffi::OsString;

#[cfg(unix)]
use std::os::unix::ffi::OsStringExt;

use bitwire_nmhost::caller;

use crate::support::{CHROMIUM_ORIGIN, FIREFOX_ID, argv, chromium, firefox};

#[test]
fn the_published_callers_are_accepted() {
    assert_eq!(caller::caller(&argv(Some(CHROMIUM_ORIGIN))), Some(chromium()));
    assert_eq!(caller::caller(&argv(Some(FIREFOX_ID))), Some(firefox()));
}

#[test]
fn a_caller_not_on_the_list_is_refused() {
    for given in [
        None,
        Some(""),
        Some("chrome-extension://otherextensionid/"),
        Some("moz-extension://bitwire@io.github.carlelieser"),
        Some("bitwire@other.example"),
        Some(CHROMIUM_ORIGIN.trim_end_matches('/')),
    ] {
        assert_eq!(caller::caller(&argv(given)), None, "{given:?}");
    }
}

#[test]
fn a_caller_that_is_not_text_is_refused() {
    #[cfg(unix)]
    let given = OsString::from_vec(vec![b'c', 0xff]);
    #[cfg(not(unix))]
    let given = OsString::from("chrome-extension://");
    let argv = vec![OsString::from("bitwire-nmhost"), given];
    assert_eq!(caller::caller(&argv), None);
}

#[test]
fn arguments_past_the_caller_are_ignored() {
    let mut argv = argv(Some(CHROMIUM_ORIGIN));
    argv.push(OsString::from("--extra"));
    assert_eq!(caller::caller(&argv), Some(chromium()));
}
