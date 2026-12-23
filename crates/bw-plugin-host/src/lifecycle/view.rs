//! What a client is shown of a plugin, every string the plugin chose
//! bounded (PLUGINS §3.2, §7.5).

use bw_core::api::plugin::text::{self, MAX_NAME_CHARS, MAX_SHORT_TEXT_CHARS, MAX_URL_CHARS};
use bw_core::api::plugin::{
    CapabilityScope, CapabilityState, CapabilityView, EngineAccessLevel, ExtensionView, PluginStatus,
    PluginView, Publisher,
};
use bw_core::plugin::{Capability, ExtensionKind, Risk};
use bw_core::ports::PluginRecord;

use crate::broker::PROVIDED;
use crate::manifest::{EngineAccess, ExtensionSettings, Hosts, Manifest, Request, Scope};

/// `manifest` as shown, its capabilities in `grants` granted.
pub fn plugin(manifest: &Manifest, grants: &[Capability], status: PluginStatus) -> PluginView {
    let info = &manifest.plugin;
    PluginView {
        id: info.id.to_string(),
        name: text::bounded(&info.name, MAX_NAME_CHARS),
        version: info.version.to_string(),
        description: text::bounded(info.description.as_deref().unwrap_or(""), MAX_SHORT_TEXT_CHARS),
        publisher: info.authors.first().map(|author| Publisher {
            name: text::bounded(author, MAX_SHORT_TEXT_CHARS),
            is_verified: false,
        }),
        homepage: info
            .homepage
            .as_ref()
            .map(|url| text::bounded(url.as_str(), MAX_URL_CHARS)),
        license: info
            .license
            .as_deref()
            .map(|license| text::bounded(license, MAX_SHORT_TEXT_CHARS)),
        status,
        is_sideloaded: true,
        has_ui: manifest
            .extensions
            .iter()
            .any(|extension| extension.kind == ExtensionKind::Ui),
        capabilities: manifest
            .capabilities
            .iter()
            .map(|request| capability(request, grants))
            .collect(),
    }
}

/// A stored plugin whose manifest no longer reads: faulted, named by its
/// id, and described by why.
pub fn unreadable(record: &PluginRecord, reason: &str) -> PluginView {
    PluginView {
        id: record.id.to_string(),
        name: record.id.to_string(),
        version: text::bounded(&record.version, MAX_NAME_CHARS),
        description: text::bounded(reason, MAX_SHORT_TEXT_CHARS),
        publisher: None,
        homepage: None,
        license: None,
        status: PluginStatus::Faulted,
        is_sideloaded: true,
        has_ui: false,
        capabilities: Vec::new(),
    }
}

/// The package's extensions, by kind and name.
pub fn extensions(manifest: &Manifest) -> Vec<ExtensionView> {
    manifest
        .extensions
        .iter()
        .map(|extension| ExtensionView {
            kind: extension.kind.into(),
            name: extension.name.to_string(),
            interval_seconds: match &extension.settings {
                ExtensionSettings::Scheduled { interval, .. } => Some(interval.as_secs()),
                _ => None,
            },
        })
        .collect()
}

fn capability(request: &Request, grants: &[Capability]) -> CapabilityView {
    let state = if !PROVIDED.contains(&request.capability) {
        CapabilityState::Unavailable
    } else if grants.contains(&request.capability) {
        CapabilityState::Granted
    } else {
        CapabilityState::Revoked
    };
    CapabilityView {
        name: request.capability.into(),
        scope: scope(&request.scope),
        risk: risk(request).into(),
        is_optional: request.is_optional,
        state,
    }
}

/// The capability's risk, raised for its widest scopes (PLUGINS §4).
pub(super) fn risk(request: &Request) -> Risk {
    match &request.scope {
        Scope::Network {
            hosts: Hosts::Any, ..
        }
        | Scope::Network { is_local: true, .. } => Risk::High,
        Scope::EngineJobs(EngineAccess::Control) => Risk::High,
        _ => request.capability.risk(),
    }
}

fn scope(scope: &Scope) -> CapabilityScope {
    match scope {
        Scope::Network { hosts, is_local } => CapabilityScope {
            is_local: Some(*is_local),
            ..reach(hosts)
        },
        Scope::Sockets { hosts, ports } => CapabilityScope {
            ports: Some(ports.clone()),
            ..reach(hosts)
        },
        Scope::Credentials { keys, purpose } => CapabilityScope {
            keys: Some(text::bounded_list(keys.iter().map(String::as_str))),
            purpose: Some(text::bounded(purpose, MAX_SHORT_TEXT_CHARS)),
            ..CapabilityScope::default()
        },
        Scope::Storage { quota } => CapabilityScope {
            quota: Some(*quota),
            ..CapabilityScope::default()
        },
        Scope::Exec { programs } => CapabilityScope {
            programs: Some(text::bounded_list(programs.iter().map(String::as_str))),
            ..CapabilityScope::default()
        },
        Scope::EngineJobs(access) => CapabilityScope {
            access: Some(level(*access)),
            ..CapabilityScope::default()
        },
        Scope::Plain => CapabilityScope::default(),
    }
}

fn reach(hosts: &Hosts) -> CapabilityScope {
    match hosts {
        Hosts::Any => CapabilityScope {
            is_any_host: Some(true),
            ..CapabilityScope::default()
        },
        Hosts::Listed(globs) => {
            let names: Vec<String> = globs.iter().map(ToString::to_string).collect();
            CapabilityScope {
                hosts: Some(text::bounded_list(names.iter().map(String::as_str))),
                ..CapabilityScope::default()
            }
        }
    }
}

fn level(access: EngineAccess) -> EngineAccessLevel {
    match access {
        EngineAccess::Read => EngineAccessLevel::Read,
        EngineAccess::Write => EngineAccessLevel::Write,
        EngineAccess::Control => EngineAccessLevel::Control,
    }
}
