//! The `[capabilities]` table (PLUGINS §4): what the plugin asks for, with
//! each capability's scope. Nothing here is granted; the user grants.

use bw_core::plugin::Capability;
use bw_core::units::parse_size;

use super::error::{ManifestError, ManifestErrorKind};
use super::glob::HostGlob;
use super::section::Section;

/// The KV quota when `storage` names none (PLUGINS §3.2).
pub const DEFAULT_KV_QUOTA: u64 = 1 << 20;
/// The largest KV quota a plugin may ask for.
pub const MAX_KV_QUOTA: u64 = 16 << 20;

/// Which hosts a network or socket capability reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hosts {
    /// `hosts = "*"`.
    Any,
    /// Only these, plus hosts the user enters in `url` settings fields.
    Listed(Vec<HostGlob>),
}

/// How far `engine.jobs` reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EngineAccess {
    Read,
    Write,
    Control,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Network {
        hosts: Hosts,
        is_local: bool,
    },
    Sockets {
        hosts: Hosts,
        ports: Vec<u16>,
    },
    Credentials {
        keys: Vec<String>,
        purpose: String,
    },
    Storage {
        quota: u64,
    },
    Exec {
        programs: Vec<String>,
    },
    EngineJobs(EngineAccess),
    /// `files.read`, `files.write`, `files.fs`, and `notify` take no parameters.
    Plain,
}

/// One capability the manifest asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub capability: Capability,
    /// Install succeeds without it (PLUGINS §3.1).
    pub is_optional: bool,
    pub scope: Scope,
}

pub(crate) fn read(section: &Section<'_>) -> Result<Vec<Request>, ManifestError> {
    let mut requests = Vec::new();
    for key in section.keys() {
        match key.as_str() {
            "files" => requests.extend(files(section)?),
            "engine" => requests.push(engine(section)?),
            name => requests.push(single(section, name)?),
        }
    }
    requests.sort_by_key(|request| request.capability);
    Ok(requests)
}

fn single(section: &Section<'_>, name: &str) -> Result<Request, ManifestError> {
    let capability = Some(name)
        .filter(|name| !name.contains('.'))
        .and_then(Capability::from_name)
        .ok_or_else(|| section.error(ManifestErrorKind::UnknownCapability, name, "is not a capability"))?;
    let table = listed_table(section, name)?;
    let scope = match capability {
        Capability::Network => network(&table)?,
        Capability::Sockets => sockets(&table)?,
        Capability::Credentials => credentials(&table)?,
        Capability::Storage => storage(&table)?,
        Capability::Exec => exec(&table)?,
        _ => Scope::Plain,
    };
    finish(table, capability, scope)
}

fn listed_table<'a>(section: &Section<'a>, key: &str) -> Result<Section<'a>, ManifestError> {
    section
        .table(key)?
        .ok_or_else(|| section.error(ManifestErrorKind::WrongType, key, "must be a table"))
}

fn finish(table: Section<'_>, capability: Capability, scope: Scope) -> Result<Request, ManifestError> {
    let is_optional = table.bool("optional")?.unwrap_or(false);
    table.finish()?;
    Ok(Request {
        capability,
        is_optional,
        scope,
    })
}

fn files(section: &Section<'_>) -> Result<Vec<Request>, ManifestError> {
    let files = listed_table(section, "files")?;
    let mut requests = Vec::new();
    for (key, capability) in [
        ("read", Capability::FilesRead),
        ("write", Capability::FilesWrite),
        ("fs", Capability::FilesFs),
    ] {
        if let Some(table) = files.table(key)? {
            requests.push(finish(table, capability, Scope::Plain)?);
        }
    }
    files.finish()?;
    Ok(requests)
}

fn engine(section: &Section<'_>) -> Result<Request, ManifestError> {
    let engine = listed_table(section, "engine")?;
    let access = match engine.required_string("jobs")? {
        "read" => EngineAccess::Read,
        "write" => EngineAccess::Write,
        "control" => EngineAccess::Control,
        _ => {
            let reason = "is not read, write, or control";
            return Err(engine.error(ManifestErrorKind::InvalidAccess, "jobs", reason));
        }
    };
    finish(engine, Capability::EngineJobs, Scope::EngineJobs(access))
}

fn hosts(table: &Section<'_>) -> Result<Hosts, ManifestError> {
    if table.value("hosts").and_then(toml::Value::as_str) == Some("*") {
        return Ok(Hosts::Any);
    }
    let texts = table.strings("hosts")?;
    let globs = texts
        .iter()
        .enumerate()
        .map(|(index, text)| {
            HostGlob::parse(text).ok_or_else(|| {
                let reason = format!("{text:?} is not a host or *.host");
                table.error(ManifestErrorKind::InvalidGlob, &format!("hosts[{index}]"), reason)
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Hosts::Listed(globs))
}

fn network(table: &Section<'_>) -> Result<Scope, ManifestError> {
    Ok(Scope::Network {
        hosts: hosts(table)?,
        is_local: table.bool("local")?.unwrap_or(false),
    })
}

fn sockets(table: &Section<'_>) -> Result<Scope, ManifestError> {
    let hosts = hosts(table)?;
    let Some(value) = table.value("ports") else {
        return Ok(Scope::Sockets {
            hosts,
            ports: Vec::new(),
        });
    };
    let wrong = || {
        table.error(
            ManifestErrorKind::WrongType,
            "ports",
            "must be a list of ports 1 to 65535",
        )
    };
    let items = value
        .as_array()
        .filter(|items| items.len() <= super::section::MAX_ITEMS)
        .ok_or_else(wrong)?;
    let ports = items
        .iter()
        .map(|item| {
            item.as_integer()
                .and_then(|port| u16::try_from(port).ok())
                .filter(|port| *port > 0)
        })
        .collect::<Option<Vec<u16>>>()
        .ok_or_else(wrong)?;
    Ok(Scope::Sockets { hosts, ports })
}

fn credentials(table: &Section<'_>) -> Result<Scope, ManifestError> {
    let keys = names(table, "keys")?;
    let purpose = table.required_string("purpose")?.to_owned();
    Ok(Scope::Credentials { keys, purpose })
}

fn storage(table: &Section<'_>) -> Result<Scope, ManifestError> {
    let Some(text) = table.string("quota")? else {
        return Ok(Scope::Storage {
            quota: DEFAULT_KV_QUOTA,
        });
    };
    let quota = parse_size(text).ok_or_else(|| {
        table.error(
            ManifestErrorKind::InvalidSize,
            "quota",
            "is not a size such as 1MiB",
        )
    })?;
    if quota > MAX_KV_QUOTA {
        return Err(table.error(ManifestErrorKind::AboveMaximum, "quota", "is more than 16MiB"));
    }
    Ok(Scope::Storage { quota })
}

fn exec(table: &Section<'_>) -> Result<Scope, ManifestError> {
    Ok(Scope::Exec {
        programs: names(table, "programs")?,
    })
}

/// A required, non-empty list of plain names: no paths, no spaces.
fn names(table: &Section<'_>, key: &str) -> Result<Vec<String>, ManifestError> {
    let texts = table.strings(key)?;
    if texts.is_empty() {
        return Err(table.error(ManifestErrorKind::MissingKey, key, "needs at least one name"));
    }
    let is_name = |text: &&str| {
        let is_charset = text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte));
        let is_sized = (1..=64).contains(&text.len());
        is_charset && is_sized && !text.starts_with('.')
    };
    match texts.iter().position(|text| !is_name(text)) {
        Some(index) => {
            let path = format!("{key}[{index}]");
            Err(table.error(ManifestErrorKind::InvalidName, &path, "is not a plain name"))
        }
        None => Ok(texts.into_iter().map(str::to_owned).collect()),
    }
}
