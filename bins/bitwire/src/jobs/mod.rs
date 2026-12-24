//! The commands that change downloads: each takes jobs by reference, asks
//! the engine once, and prints one line per job it changed.

pub mod control;
pub mod mv;
mod named;
mod report;
pub mod rm;

pub use self::named::{Named, resolve_all};
pub use self::report::{Report, Verb, printed};

pub const PAUSE: Verb = Verb {
    method: "job.pause",
    done: "Paused",
    participle: "paused",
};
pub const RESUME: Verb = Verb {
    method: "job.resume",
    done: "Resumed",
    participle: "resumed",
};
pub const RETRY: Verb = Verb {
    method: "job.retry",
    done: "Retried",
    participle: "retried",
};
pub const MOVE: Verb = Verb {
    method: "job.move",
    done: "Moved",
    participle: "moved",
};
pub const REMOVE: Verb = Verb {
    method: "job.remove",
    done: "Removed",
    participle: "removed",
};
