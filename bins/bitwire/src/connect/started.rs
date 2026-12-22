//! What the CLI says when the engine it waits for does not answer: worded
//! from the start's outcome, the engine's exit status by `bw_core::exit`,
//! and the engine's own reason on stderr.

use std::io;
use std::path::Path;
use std::time::Duration;

use bw_core::exit::Refusal;
use bw_core::paths::Endpoint;

use super::attempt::shown;
use super::launch::Exited;
use crate::exit;
use crate::failure::Failure;

impl Failure {
    pub(super) fn refused_token(endpoint: &Endpoint) -> Self {
        let message = format!("the engine at {} refused the access token", shown(endpoint));
        Self::new(exit::ENGINE_UNAVAILABLE, message)
    }

    pub(super) fn not_listening(endpoint: &Endpoint, attempts: u32, poll: Duration) -> Self {
        let waited = poll.saturating_mul(attempts).as_secs();
        let message = format!(
            "the engine didn't listen at {} within {waited} s",
            shown(endpoint)
        );
        Self::new(exit::ENGINE_UNAVAILABLE, message)
    }

    pub(super) fn held_elsewhere(data_dir: &Path, endpoint: &Endpoint) -> Self {
        let message = format!(
            "an engine holds {} but does not listen at {}",
            data_dir.display(),
            shown(endpoint)
        );
        Self::new(exit::ENGINE_UNAVAILABLE, message).hint("stop that engine, then run the command again.")
    }

    pub(super) fn not_started(error: &io::Error) -> Self {
        Self::new(
            exit::ENGINE_UNAVAILABLE,
            format!("Bitwire can't start the engine: {error}"),
        )
        .hint("install bitwired beside bitwire or on the PATH.")
    }

    pub(super) fn lost(error: &io::Error) -> Self {
        let message = format!("Bitwire lost track of the engine it started: {error}");
        Self::new(exit::ENGINE_UNAVAILABLE, message)
    }

    /// The engine this run started ended before it listened.
    pub(super) fn ended(exited: &Exited) -> Self {
        let refusal = exited.code.and_then(Refusal::of_status);
        let reason = reason_in(&exited.said)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{} ({})", meaning(refusal), status(exited.code)));
        let failure = Self::new(
            exit::ENGINE_UNAVAILABLE,
            format!("the engine didn't start: {reason}"),
        );
        match fix(refusal) {
            Some(fix) => failure.hint(fix),
            None => failure,
        }
    }
}

fn meaning(refusal: Option<Refusal>) -> &'static str {
    match refusal {
        Some(Refusal::AlreadyRunning) => "another engine holds its data folder",
        Some(Refusal::NewerDatabase) => "its data was written by a newer Bitwire",
        Some(Refusal::InvalidSettings) => "it refused its settings",
        Some(Refusal::InvalidPolicy) => "the managed policy can't be applied",
        None => "it stopped",
    }
}

fn fix(refusal: Option<Refusal>) -> Option<&'static str> {
    match refusal? {
        Refusal::NewerDatabase => Some("update Bitwire."),
        Refusal::InvalidSettings => Some("correct the setting it names, then run the command again."),
        Refusal::InvalidPolicy => Some("ask your administrator to fix the managed policy."),
        Refusal::AlreadyRunning => None,
    }
}

fn status(code: Option<i32>) -> String {
    match code {
        Some(code) => format!("exit status {code}"),
        None => "ended by a signal".to_owned(),
    }
}

/// The first thing the engine said, without its `bitwired: ` prefix.
fn reason_in(said: &str) -> Option<&str> {
    let line = said.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(line.strip_prefix("bitwired: ").unwrap_or(line))
}
