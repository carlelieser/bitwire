use crate::catalog::{Method, inline, method, reference};
use bw_core::api::Scope;
use bw_core::api::capture::{
    CaptureSettings, ConnectParams, ListConnectedResult, ListRecentParams, ListRecentResult,
    SetSiteRuleParams,
};

pub const CAPTURE: [Method; 5] = [
    Method {
        is_capture: true,
        params: Some(inline::<ConnectParams>),
        ..method(
            "capture.connect",
            "Records that a browser's extension connected to this engine.",
            Scope::Capture,
        )
    },
    Method {
        is_capture: true,
        result: reference::<ListConnectedResult>,
        ..method(
            "capture.listConnected",
            "Every browser whose extension has connected to this engine.",
            Scope::Capture,
        )
    },
    Method {
        is_capture: true,
        params: Some(inline::<ListRecentParams>),
        result: reference::<ListRecentResult>,
        ..method(
            "capture.listRecent",
            "Captured jobs, newest first, as name, progress, and state.",
            Scope::Capture,
        )
    },
    Method {
        is_capture: true,
        result: reference::<CaptureSettings>,
        ..method(
            "capture.getSettings",
            "The capture settings the extension reads: the size threshold, the site rules, and when the add dialog shows.",
            Scope::Capture,
        )
    },
    Method {
        is_capture: true,
        params: Some(inline::<SetSiteRuleParams>),
        result: reference::<CaptureSettings>,
        ..method(
            "capture.setSiteRule",
            "Sets one site's rule to always or never capture; `default` removes it.",
            Scope::Capture,
        )
    },
];
