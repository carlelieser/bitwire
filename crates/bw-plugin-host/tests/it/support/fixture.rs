use bw_plugin_host::host::bindings::exports::bitwire::plugin::resolver::{Locator, ResolveRequest};
pub use bw_testkit::plugin_fixture::{Profile, component};

use super::host::request;

/// Cases: `kv`, `log`, `loop`, `alloc:<n>`.
pub fn asking(case: &str) -> ResolveRequest {
    let mut asking = request();
    asking.input = Locator::Url(format!("fixture:{case}"));
    asking
}
