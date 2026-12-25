//! What the CLI says when the engine it waits for does not answer: worded
//! from the start's outcome, the engine's exit status by `bw_core::exit`,
//! and the refusal the engine marked on stderr.

use std::io;
use std::path::Path;
use std::time::Duration;

use bw_core::exit::{Refusal, Refused};
use bw_core::location::Location;
use bw_core::own_path::in_full;
use bw_core::paths::Endpoint;
use bw_rpc_client::start::StartError;

use super::attempt::shown;
use super::launch::Exited;
use crate::failure::Failure;

impl Failure {
    pub(super) fn refused_token(endpoint: &Endpoint) -> Self {
        let message = format!("the engine at {} refused the access token", shown(endpoint));
        Self::unreachable(message)
    }

    pub(super) fn not_listening(endpoint: &Endpoint, waited: Duration) -> Self {
        let waited = waited.as_secs();
        let message = format!(
            "the engine didn't listen at {} within {waited} s",
            shown(endpoint)
        );
        Self::unreachable(message)
    }

    pub(super) fn held_elsewhere(data_dir: &Path, endpoint: &Endpoint) -> Self {
        let message = format!(
            "an engine holds {} but does not listen at {}",
            data_dir.display(),
            shown(endpoint)
        );
        Self::unreachable(message).hint("stop that engine, then run the command again.")
    }

    pub(super) fn not_started(error: &StartError) -> Self {
        let unavailable = |message: String| Self::unreachable(message);
        match error {
            StartError::Missing { .. } => unavailable(format!("Bitwire can't start the engine: {error}"))
                .hint("install bitwired beside bitwire or on the PATH."),
            StartError::Refused { .. } => unavailable(format!("Bitwire can't start the engine: {error}")),
        }
    }

    pub(super) fn lost(error: &io::Error) -> Self {
        let message = format!("Bitwire lost track of the engine it started: {error}");
        Self::unreachable(message)
    }

    /// The engine this run started ended before it listened: worded from
    /// the refusal it marked, else from its exit status. The engine's
    /// stderr names no path, so the folders this run asked for, `at`, are
    /// named in full in their roles' place: a refused data folder in the
    /// Product owner's sentence, any other reason by `in_full` (A-140).
    pub(super) fn ended(exited: &Exited, at: &Location) -> Self {
        let data = at.data();
        let (marked, _) = Refused::read(&exited.said);
        let refusal = match &marked {
            Some(refused) => refused.kind,
            None => exited.code.and_then(Refusal::of_status),
        };
        let settings = at.config().join(bw_core::paths::CONFIG_FILE);
        let sentence = match marked.as_ref().filter(|refused| refused.kind.is_some()) {
            Some(refused) => refused.sentence(data, &settings),
            None => refusal.and_then(|refusal| refusal.data_folder_sentence(data, marked.as_ref())),
        };
        if let Some(sentence) = sentence {
            return Self::unreachable(sentence);
        }
        let reason = match marked {
            Some(refused) => format!(
                "{}: {}",
                meaning(refusal),
                in_full(&refused.reason, data, at.config())
            ),
            None => format!("{} ({})", meaning(refusal), status(exited.code)),
        };
        let failure = Self::unreachable(format!("the engine didn't start: {reason}"));
        match fix(refusal) {
            Some(fix) => failure.hint(fix),
            None => failure,
        }
    }
}

/// What else the engine said, each line as `-v` shows it: its notices
/// and warnings, never the refusal it opened with, with the folders this
/// run asked for, `at`, named in full in their roles' place.
pub(super) fn said_besides<'a>(exited: &'a Exited, at: &'a Location) -> impl Iterator<Item = String> + 'a {
    let (_, besides) = Refused::read(&exited.said);
    besides
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let line = line.strip_prefix("bitwired: ").unwrap_or(line);
            format!("the engine said: {}", in_full(line, at.data(), at.config()))
        })
}

fn meaning(refusal: Option<Refusal>) -> &'static str {
    match refusal {
        Some(Refusal::AlreadyRunning) => "another engine holds its data folder",
        Some(Refusal::NewerDatabase) => "its data was written by a newer Bitwire",
        Some(Refusal::InvalidSettings | Refusal::InvalidConfigFile) => "it refused its settings",
        Some(Refusal::InvalidPolicy) => "the managed policy can't be applied",
        Some(
            Refusal::DataFolderForeign
            | Refusal::ForeignLinkAbove
            | Refusal::DataFolderNotPrivate
            | Refusal::DataFolderUnkept
            | Refusal::DataFolderPathNotUnicode
            | Refusal::OthersCanChange,
        ) => "it refused its data folder",
        Some(Refusal::Unknown) => "it refused to start",
        None => "it stopped",
    }
}

fn fix(refusal: Option<Refusal>) -> Option<&'static str> {
    match refusal? {
        Refusal::NewerDatabase => Some("update Bitwire."),
        Refusal::InvalidSettings | Refusal::InvalidConfigFile => {
            Some("correct the setting it names, then run the command again.")
        }
        Refusal::InvalidPolicy => Some("ask your administrator to fix the managed policy."),
        Refusal::AlreadyRunning
        | Refusal::DataFolderForeign
        | Refusal::ForeignLinkAbove
        | Refusal::DataFolderNotPrivate
        | Refusal::DataFolderUnkept
        | Refusal::DataFolderPathNotUnicode
        | Refusal::OthersCanChange
        | Refusal::Unknown => None,
    }
}

fn status(code: Option<i32>) -> String {
    match code {
        Some(code) => format!("exit status {code}"),
        None => "ended by a signal".to_owned(),
    }
}
