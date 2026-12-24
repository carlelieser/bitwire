//! The commands that change downloads.

pub mod control;
pub mod mv;
pub mod rm;

pub struct Verb {
    pub method: &'static str,
    pub done: &'static str,
    pub participle: &'static str,
}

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
