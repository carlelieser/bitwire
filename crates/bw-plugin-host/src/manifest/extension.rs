//! `[[extension]]` tables and the keys each kind takes (PLUGINS §3.1).

use std::time::Duration;

use bw_core::plugin::{ExtensionKind, ExtensionName};
use bw_core::units::parse_duration;

use super::dispatch::{ResolverDispatch, read_dispatch, read_matches};
use super::error::{ManifestError, ManifestErrorKind};
use super::section::Section;
use crate::wit::{API_VERSION, DEFERRED_INTERFACES};

/// The shortest interval a scheduled task may ask for.
pub const MIN_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// The longest `when` predicate (PLUGINS §7.3).
pub const MAX_PREDICATE_BYTES: usize = 256;
/// Engine event kinds an event handler may subscribe to (PLUGINS §3.1).
pub const EVENT_KINDS: [&str; 6] = [
    "job.added",
    "job.state",
    "job.updated",
    "job.removed",
    "job.completed",
    "job.failed",
];

/// Keys each kind takes besides `kind` and `name`.
const KIND_KEYS: [(ExtensionKind, &[&str]); 7] = [
    (
        ExtensionKind::Resolver,
        &["match", "mime", "extensions", "magnet", "resolve-again-depth"],
    ),
    (ExtensionKind::RequestSigner, &["match"]),
    (ExtensionKind::PostProcessor, &["scope"]),
    (ExtensionKind::Notifier, &[]),
    (ExtensionKind::EventHandler, &["events", "when"]),
    (ExtensionKind::Scheduled, &["interval", "run-on-start"]),
    (ExtensionKind::Ui, &[]),
];

/// What a post-processing step runs over (PLUGINS §5.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostScope {
    Resource,
    Job,
    Batch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionSettings {
    Resolver(ResolverDispatch),
    RequestSigner(Vec<super::glob::UrlGlob>),
    PostProcessor(PostScope),
    Notifier,
    EventHandler {
        events: Vec<String>,
        when: Option<String>,
    },
    Scheduled {
        interval: Duration,
        is_run_on_start: bool,
    },
    Ui,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extension {
    pub kind: ExtensionKind,
    pub name: ExtensionName,
    pub settings: ExtensionSettings,
}

pub(crate) fn read(section: &Section<'_>) -> Result<Extension, ManifestError> {
    let kind_name = section.required_string("kind")?;
    let kind = ExtensionKind::from_name(kind_name)
        .filter(|kind| !DEFERRED_INTERFACES.contains(&kind.name()))
        .ok_or_else(|| {
            let reason = format!("{kind_name:?} is not an extension kind of bitwire:plugin@{API_VERSION}");
            section.error(ManifestErrorKind::UnknownKind, "kind", reason)
        })?;
    check_keys(section, kind)?;
    let name = match section.string("name")? {
        Some(text) => text
            .parse()
            .map_err(|error: bw_core::plugin::ExtensionNameError| {
                section.error(ManifestErrorKind::InvalidName, "name", error.to_string())
            })?,
        None => ExtensionName::main(),
    };
    let settings = settings(section, kind)?;
    Ok(Extension { kind, name, settings })
}

/// Refuses a key another kind takes before the unknown-key check, so the
/// error says which kind it belongs to.
fn check_keys(section: &Section<'_>, kind: ExtensionKind) -> Result<(), ManifestError> {
    let own = keys_of(kind);
    for key in section.keys() {
        let is_own = own.contains(&key.as_str()) || matches!(key.as_str(), "kind" | "name");
        let owner = KIND_KEYS.iter().find(|(_, keys)| keys.contains(&key.as_str()));
        if let (false, Some((owner, _))) = (is_own, owner) {
            let reason = format!("is a {owner} key, not a {kind} key");
            return Err(section.error(ManifestErrorKind::KeyNotForKind, key, reason));
        }
    }
    Ok(())
}

fn keys_of(kind: ExtensionKind) -> &'static [&'static str] {
    KIND_KEYS
        .iter()
        .find(|(owner, _)| *owner == kind)
        .map_or(&[], |(_, keys)| keys)
}

fn settings(section: &Section<'_>, kind: ExtensionKind) -> Result<ExtensionSettings, ManifestError> {
    Ok(match kind {
        ExtensionKind::Protocol | ExtensionKind::Verifier => {
            let reason = format!("{kind} arrives after bitwire:plugin@{API_VERSION}");
            return Err(section.error(ManifestErrorKind::UnknownKind, "kind", reason));
        }
        ExtensionKind::Resolver => ExtensionSettings::Resolver(read_dispatch(section)?),
        ExtensionKind::RequestSigner => {
            let matches = read_matches(section)?;
            if matches.is_empty() {
                return Err(section.error(ManifestErrorKind::MissingKey, "match", "is required"));
            }
            ExtensionSettings::RequestSigner(matches)
        }
        ExtensionKind::PostProcessor => ExtensionSettings::PostProcessor(scope(section)?),
        ExtensionKind::Notifier => ExtensionSettings::Notifier,
        ExtensionKind::EventHandler => event_handler(section)?,
        ExtensionKind::Scheduled => scheduled(section)?,
        ExtensionKind::Ui => ExtensionSettings::Ui,
    })
}

fn scope(section: &Section<'_>) -> Result<PostScope, ManifestError> {
    match section.string("scope")? {
        None | Some("resource") => Ok(PostScope::Resource),
        Some("job") => Ok(PostScope::Job),
        Some("batch") => Ok(PostScope::Batch),
        Some(_) => Err(section.error(
            ManifestErrorKind::InvalidScope,
            "scope",
            "is not resource, job, or batch",
        )),
    }
}

fn event_handler(section: &Section<'_>) -> Result<ExtensionSettings, ManifestError> {
    let events = section.strings("events")?;
    if events.is_empty() {
        return Err(section.error(ManifestErrorKind::MissingKey, "events", "is required"));
    }
    if let Some(unknown) = events.iter().find(|event| !EVENT_KINDS.contains(event)) {
        let reason = format!("{unknown:?} is not an engine event kind");
        return Err(section.error(ManifestErrorKind::UnknownEvent, "events", reason));
    }
    let when = section.string("when")?;
    if when.is_some_and(|predicate| predicate.len() > MAX_PREDICATE_BYTES) {
        let reason = format!("is longer than {MAX_PREDICATE_BYTES} bytes");
        return Err(section.error(ManifestErrorKind::TooLong, "when", reason));
    }
    Ok(ExtensionSettings::EventHandler {
        events: events.into_iter().map(str::to_owned).collect(),
        when: when.map(str::to_owned),
    })
}

fn scheduled(section: &Section<'_>) -> Result<ExtensionSettings, ManifestError> {
    let text = section.required_string("interval")?;
    let interval = parse_duration(text).ok_or_else(|| {
        section.error(
            ManifestErrorKind::InvalidDuration,
            "interval",
            "is not a duration such as 6h",
        )
    })?;
    if interval < MIN_INTERVAL {
        return Err(section.error(ManifestErrorKind::BelowMinimum, "interval", "is shorter than 5m"));
    }
    Ok(ExtensionSettings::Scheduled {
        interval,
        is_run_on_start: section.bool("run-on-start")?.unwrap_or(false),
    })
}
