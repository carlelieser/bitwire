//! `api.hello`, the call every connection opens with, listed first.

use super::{Method, inline, method, reference};
use bw_core::api::{HelloParams, HelloResult, Scope};

pub const API_METHODS: [Method; 1] = [Method {
    params: Some(inline::<HelloParams>),
    result: reference::<HelloResult>,
    is_capture: true,
    ..method(
        "api.hello",
        "Opens the session: checks the token, selects the API version, and lists the methods this connection's scope may call.",
        Scope::Capture,
    )
}];
