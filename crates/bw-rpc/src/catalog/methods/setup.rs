use crate::catalog::{Method, inline, method, reference};
use bw_core::api::Scope;
use bw_core::api::events::{SubscribeParams, SubscribeResult, UnsubscribeParams};
use bw_core::api::fs::{FreeSpaceParams, FreeSpaceResult};
use bw_core::api::history::{CountExpiredParams, CountExpiredResult};
use bw_core::api::proxy::{ResolveForParams, SetProxyPasswordParams};
use bw_core::api::queue::{
    QueueCreateParams, QueueIdParams, QueueListResult, QueueMoveParams, QueueUpdateParams, QueueView,
};
use bw_core::api::settings::{SettingsPatch, SettingsResetParams, SettingsView};

pub const SETUP: [Method; 17] = [
    Method {
        params: Some(inline::<FreeSpaceParams>),
        result: reference::<FreeSpaceResult>,
        ..method(
            "fs.freeSpace",
            "The room on the volume a download would land on, and the volume's name.",
            Scope::Admin,
        )
    },
    Method {
        result: reference::<QueueListResult>,
        ..method(
            "queue.list",
            "Every queue, the default first, then in the user's order.",
            Scope::Read,
        )
    },
    Method {
        params: Some(inline::<QueueCreateParams>),
        result: reference::<QueueView>,
        ..method("queue.create", "Creates a queue.", Scope::Control)
    },
    Method {
        params: Some(inline::<QueueUpdateParams>),
        result: reference::<QueueView>,
        ..method(
            "queue.update",
            "Renames a queue or changes its limit or folder.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<QueueIdParams>),
        ..method(
            "queue.remove",
            "Removes a queue after moving its jobs to the default queue.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<QueueIdParams>),
        result: reference::<QueueView>,
        ..method(
            "queue.pause",
            "Holds a queue and pauses its unfinished jobs.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<QueueIdParams>),
        result: reference::<QueueView>,
        ..method(
            "queue.resume",
            "Releases a queue and queues again the jobs queue.pause paused.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<QueueMoveParams>),
        result: reference::<QueueListResult>,
        ..method(
            "queue.move",
            "Moves a queue among the user queues; the default queue stays first.",
            Scope::Control,
        )
    },
    Method {
        result: reference::<SettingsView>,
        ..method(
            "settings.get",
            "Every engine setting in effect. A key without a default (`limits.download`, \
             `proxy.manual.host`, `proxy.manual.port`, `proxy.manual.user`, `proxy.passwordRemoved`) \
             is absent while it has no value, never `null`. `proxy.manual.passwordSaved` and \
             `proxy.passwordRemoved` are read only.",
            Scope::Read,
        )
    },
    Method {
        params: Some(inline::<SettingsPatch>),
        result: reference::<SettingsView>,
        ..method(
            "settings.patch",
            "Changes the given settings; one invalid value changes none.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<SettingsResetParams>),
        result: reference::<SettingsView>,
        ..method(
            "settings.reset",
            "Puts the given settings back to the defaults; with no keys, every setting but the categories and `welcome.version`.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<SetProxyPasswordParams>),
        result: reference::<SettingsView>,
        ..method(
            "proxy.setPassword",
            "Saves the manual proxy's password in the credential store, in place of any saved, for \
             the proxy in effect; never read back. A change of the proxy's type, host, port or user \
             deletes it. Refused while `proxy.manual.user` is unset.",
            Scope::Admin,
        )
    },
    Method {
        result: reference::<SettingsView>,
        ..method(
            "proxy.clearPassword",
            "Deletes the manual proxy's saved password, if there is one.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<ResolveForParams>),
        result: reference::<bw_core::api::proxy::ProxyRoute>,
        ..method(
            "proxy.resolveFor",
            "Which proxy applies to a URL, by the same rule downloads use: a manual proxy \
             reports its type, host, port and saved password, a target that bypasses it or \
             goes direct reports `direct`, and a manual proxy without a host or port, or \
             with a user and no saved password, reports `unusable`.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<CountExpiredParams>),
        result: reference::<CountExpiredResult>,
        ..method(
            "history.countExpired",
            "How many finished downloads a history.retention value would remove now; removes none.",
            Scope::Read,
        )
    },
    Method {
        params: Some(inline::<SubscribeParams>),
        result: reference::<SubscribeResult>,
        ..method(
            "events.subscribe",
            "Starts pushing event notifications.",
            Scope::Read,
        )
    },
    Method {
        params: Some(inline::<UnsubscribeParams>),
        ..method("events.unsubscribe", "Stops a subscription.", Scope::Read)
    },
];
