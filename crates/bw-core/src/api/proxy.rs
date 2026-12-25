//! The manual proxy's password is written and never read back.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::request::Secret;

pub const MAX_PROXY_PASSWORD_BYTES: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetProxyPasswordParams {
    /// 1 to 1,024 bytes, kept in the credential store in place of any saved before.
    pub password: Secret,
}
