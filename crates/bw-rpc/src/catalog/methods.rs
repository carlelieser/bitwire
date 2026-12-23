//! The methods themselves, in the order the OpenRPC document lists them.

use super::{Method, inline, method, reference};
use bw_core::api::Scope;
use bw_core::api::add::{AddParams, AddResult};
use bw_core::api::commands::{GetParams, RefreshParams, RetryParams, UpdateParams};
use bw_core::api::counts::CountsResult;
use bw_core::api::duplicates::{CheckDuplicatesParams, CheckDuplicatesResult};
use bw_core::api::engine::{EngineLimits, EngineStatus, SetLimitsParams};
use bw_core::api::events::{SubscribeParams, SubscribeResult, UnsubscribeParams};
use bw_core::api::fs::{FreeSpaceParams, FreeSpaceResult};
use bw_core::api::history::{CountExpiredParams, CountExpiredResult};
use bw_core::api::job::{JobView, JobsResult, ListParams, ListResult, MoveParams, ProbeParams, ProbeResult};
use bw_core::api::names::{PreviewNamesParams, PreviewNamesResult};
use bw_core::api::queue::{
    QueueCreateParams, QueueIdParams, QueueListResult, QueueMoveParams, QueueUpdateParams, QueueView,
};
use bw_core::api::remove::{RemoveParams, RemoveResult, RestoreParams, RestoreResult};
use bw_core::api::select::Selection;
use bw_core::api::settings::{SettingsPatch, SettingsResetParams, SettingsView};

pub const METHODS: [Method; 35] = [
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
        params: Some(inline::<SetLimitsParams>),
        result: reference::<EngineLimits>,
        ..method(
            "engine.setLimits",
            "Sets the engine's download limit, which applies to running jobs at once.",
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
        ..method(
            "job.list",
            "Jobs oldest first or in a sort, a page at a time.",
            Scope::Read,
        )
    },
    Method {
        result: reference::<CountsResult>,
        ..method(
            "job.counts",
            "How many jobs there are in all, in each state, queue, and category, as the sidebar counts them.",
            Scope::Read,
        )
    },
    Method {
        params: Some(inline::<CheckDuplicatesParams>),
        result: reference::<CheckDuplicatesResult>,
        ..method(
            "job.checkDuplicates",
            "Which inputs job.add would treat as duplicates of a job or of an earlier row.",
            Scope::Read,
        )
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
        params: Some(inline::<PreviewNamesParams>),
        result: reference::<PreviewNamesResult>,
        ..method(
            "job.previewNames",
            "What job.add would do to each row's name now; advice, as nothing is reserved.",
            Scope::Admin,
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
            "Gives a failed job a new link and queues it again. A link on another origin is \
             refused while the job holds saved secrets, which go only to their own.",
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
            "Puts the given settings back to the defaults; with no keys, every setting but the categories.",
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
