//! `proxy.setPassword` and `proxy.clearPassword`: the manual proxy's
//! password, written and never read back (ARCHITECTURE §12.3).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::request::Secret;

/// The most bytes the manual proxy's password may hold.
pub const MAX_PROXY_PASSWORD_BYTES: usize = 1024;

/// `proxy.setPassword`: the password the manual proxy's user signs in with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetProxyPasswordParams {
    /// 1 to 1,024 bytes, kept in the credential store in place of any saved before.
    pub password: Secret,
}
