use crate::catalog::{Method, inline, method, reference};
use bw_core::api::Scope;
use bw_core::api::add::{AddParams, AddResult};
use bw_core::api::commands::{GetParams, InputParams, InputResult, RefreshParams, RetryParams, UpdateParams};
use bw_core::api::counts::CountsResult;
use bw_core::api::diagnostics::DiagnosticsResult;
use bw_core::api::duplicates::{CheckDuplicatesParams, CheckDuplicatesResult};
use bw_core::api::engine::{EngineLimits, EngineStatus, SetLimitsParams};
use bw_core::api::job::{JobView, JobsResult, ListParams, ListResult, MoveParams, ProbeParams, ProbeResult};
use bw_core::api::names::{PreviewNamesParams, PreviewNamesResult};
use bw_core::api::remove::{RemoveParams, RemoveResult, RestoreParams, RestoreResult};
use bw_core::api::select::Selection;

pub const ENGINE_AND_JOBS: [Method; 23] = [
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
        result: reference::<DiagnosticsResult>,
        ..method(
            "engine.diagnostics",
            "The engine's part of a diagnostics file: versions, uptime, counts, changed settings, plugins, and recent warnings; nothing of a job, no path, no secret.",
            Scope::Admin,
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
        params: Some(inline::<InputParams>),
        result: reference::<InputResult>,
        ..method(
            "job.input",
            "The job's stored link, exactly as it was given.",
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
];
