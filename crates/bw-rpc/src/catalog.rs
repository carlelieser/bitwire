//! Every method the server answers after `api.hello`, with the scope it
//! needs and the schemas the OpenRPC document is built from.

use bw_core::api::Scope;
use bw_core::api::add::{AddParams, AddResult};
use bw_core::api::commands::{GetParams, RefreshParams, RetryParams, UpdateParams};
use bw_core::api::engine::EngineStatus;
use bw_core::api::events::{SubscribeParams, SubscribeResult, UnsubscribeParams};
use bw_core::api::fs::{FreeSpaceParams, FreeSpaceResult};
use bw_core::api::job::{JobView, JobsResult, ListParams, ListResult, MoveParams, ProbeParams, ProbeResult};
use bw_core::api::queue::{
    QueueCreateParams, QueueIdParams, QueueListResult, QueueMoveParams, QueueUpdateParams, QueueView,
};
use bw_core::api::remove::{RemoveParams, RemoveResult, RestoreParams, RestoreResult};
use bw_core::api::select::Selection;
use bw_core::api::settings::{SettingsPatch, SettingsResetParams, SettingsView};
use schemars::{JsonSchema, Schema, SchemaGenerator};

type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

pub struct Method {
    pub name: &'static str,
    pub summary: &'static str,
    pub scope: Scope,
    /// Also callable with the `capture` scope (ARCHITECTURE §9.1).
    pub is_capture: bool,
    /// `None` for methods without params.
    pub params: Option<SchemaFn>,
    pub result: SchemaFn,
}

fn inline<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
    generator.root_schema_for::<T>()
}

fn reference<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<T>()
}

const fn method(name: &'static str, summary: &'static str, scope: Scope) -> Method {
    Method {
        name,
        summary,
        scope,
        is_capture: false,
        params: None,
        result: reference::<()>,
    }
}

pub const METHODS: [Method; 30] = [
    Method {
        is_capture: true,
        result: reference::<EngineStatus>,
        ..method(
            "engine.status",
            "Engine version, job counts, and whether any job was ever added.",
            Scope::Read,
        )
    },
    Method {
        result: reference::<JobsResult>,
        ..method("engine.pauseAll", "Pauses every unfinished job.", Scope::Control)
    },
    Method {
        result: reference::<JobsResult>,
        ..method(
            "engine.resumeAll",
            "Queues again the jobs engine.pauseAll paused.",
            Scope::Control,
        )
    },
    Method {
        ..method(
            "engine.shutdown",
            "Checkpoints every running job and stops the engine.",
            Scope::Admin,
        )
    },
    Method {
        params: Some(inline::<GetParams>),
        result: reference::<JobView>,
        ..method(
            "job.get",
            "One job, with the parts include asks for.",
            Scope::Read,
        )
    },
    Method {
        params: Some(inline::<ListParams>),
        result: reference::<ListResult>,
        ..method("job.list", "Jobs oldest first, a page at a time.", Scope::Read)
    },
    Method {
        is_capture: true,
        params: Some(inline::<ProbeParams>),
        result: reference::<ProbeResult>,
        ..method(
            "job.probe",
            "What a download would be, without adding it.",
            Scope::Read,
        )
    },
    Method {
        is_capture: true,
        params: Some(inline::<AddParams>),
        result: reference::<AddResult>,
        ..method(
            "job.add",
            "Adds one job per input; adds none if any input is refused.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<Selection>),
        result: reference::<JobsResult>,
        ..method("job.pause", "Pauses jobs.", Scope::Control)
    },
    Method {
        params: Some(inline::<Selection>),
        result: reference::<JobsResult>,
        ..method("job.resume", "Queues paused jobs again.", Scope::Control)
    },
    Method {
        params: Some(inline::<RemoveParams>),
        result: reference::<RemoveResult>,
        ..method(
            "job.remove",
            "Removes jobs, and their files if asked.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<RestoreParams>),
        result: reference::<RestoreResult>,
        ..method(
            "job.restore",
            "Brings back the jobs a job.remove took off the list, while its undo is open.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<UpdateParams>),
        result: reference::<JobView>,
        ..method(
            "job.update",
            "Renames an unfinished job or moves it to another folder or queue.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<RetryParams>),
        result: reference::<JobsResult>,
        ..method("job.retry", "Queues failed jobs again.", Scope::Control)
    },
    Method {
        is_capture: true,
        params: Some(inline::<RefreshParams>),
        result: reference::<JobView>,
        ..method(
            "job.refreshSource",
            "Gives a failed job a new link and queues it again.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<Selection>),
        result: reference::<RemoveResult>,
        ..method(
            "job.forget",
            "Removes jobs and erases what the engine kept of them.",
            Scope::Control,
        )
    },
    Method {
        params: Some(inline::<MoveParams>),
        result: reference::<JobsResult>,
        ..method(
            "job.move",
            "Moves jobs to another queue or place in their queue; moves none if an id is unknown.",
            Scope::Control,
        )
    },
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
        ..method("settings.get", "Every engine setting in effect.", Scope::Read)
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
            "Puts the given settings, or every one, back to the defaults.",
            Scope::Admin,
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

pub fn find(name: &str) -> Option<&'static Method> {
    METHODS.iter().find(|method| method.name == name)
}

/// Whether a connection granted `granted` may call `method`.
pub fn allows(granted: Scope, method: &Method) -> bool {
    match granted {
        Scope::Admin => true,
        Scope::Capture => method.is_capture,
        _ => granted >= method.scope,
    }
}
