//! The fixture plugin, `fixtures/resolver` (built by
//! [`bw_testkit::plugin_fixture`]), and the requests that pick its cases.

use bw_plugin_host::host::bindings::exports::bitwire::plugin::resolver::{Locator, ResolveRequest};
pub use bw_testkit::plugin_fixture::{Profile, component};

use super::host::request;

/// A request for the fixture's case `case` (`kv`, `log`, `loop`, `alloc:<n>`).
pub fn asking(case: &str) -> ResolveRequest {
    let mut asking = request();
    asking.input = Locator::Url(format!("fixture:{case}"));
    asking
}
