//! `bitwire-plugin.toml` (PLUGINS §3.1): parsed into typed values, with a
//! typed refusal for anything the format does not allow.

mod capability;
mod dispatch;
mod error;
mod extension;
mod glob;
mod host;
mod info;
mod limits;
mod place;
mod section;

use bw_core::plugin::ExtensionKind;
use toml::Table;

pub use self::capability::{DEFAULT_KV_QUOTA, EngineAccess, Hosts, MAX_KV_QUOTA, Request, Scope};
pub use self::dispatch::{MAX_RESOLVE_AGAIN_DEPTH, ResolverDispatch};
pub use self::error::{ManifestError, ManifestErrorKind};
pub use self::extension::{EVENT_KINDS, Extension, ExtensionSettings, MIN_INTERVAL, PostScope};
pub use self::glob::{HostGlob, UrlGlob};
pub use self::host::{Host, HostKind};
pub use self::info::PluginInfo;
pub use self::limits::{DEFAULT_MEMORY, Limits, MAX_MEMORY, MAX_TIMEOUT};
pub use self::place::Place;
use self::section::Section;
pub use self::section::{MAX_ITEMS, MAX_STRING_BYTES};

/// The largest manifest, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub plugin: PluginInfo,
    pub extensions: Vec<Extension>,
    /// What the plugin asks for, by capability; granting is the user's.
    pub capabilities: Vec<Request>,
    pub limits: Limits,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        if text.len() > MAX_MANIFEST_BYTES {
            let reason = format!("is larger than {MAX_MANIFEST_BYTES} bytes");
            return Err(ManifestError::new(ManifestErrorKind::TooLarge, "", reason));
        }
        let table: Table = text.parse().map_err(|error: toml::de::Error| {
            ManifestError::new(ManifestErrorKind::Syntax, "", error.message())
        })?;
        let root = Section::new("", &table);
        let plugin = root
            .table("plugin")?
            .ok_or_else(|| root.error(ManifestErrorKind::MissingKey, "plugin", "is required"))?;
        let manifest = Self {
            plugin: info::read(&plugin)?,
            extensions: extensions(&root)?,
            capabilities: root
                .table("capabilities")?
                .map_or(Ok(Vec::new()), |section| capability::read(&section))?,
            limits: limits::read(root.table("limits")?)?,
        };
        plugin.finish()?;
        root.finish()?;
        Ok(manifest)
    }

    /// The capability the manifest asks for, if it does.
    pub fn request(&self, capability: bw_core::plugin::Capability) -> Option<&Request> {
        self.capabilities
            .iter()
            .find(|request| request.capability == capability)
    }
}

fn extensions(root: &Section<'_>) -> Result<Vec<Extension>, ManifestError> {
    let Some(value) = root.value("extension") else {
        return Ok(Vec::new());
    };
    let wrong = || {
        root.error(
            ManifestErrorKind::WrongType,
            "extension",
            "must be an array of tables",
        )
    };
    let items = value.as_array().ok_or_else(wrong)?;
    if items.len() > MAX_ITEMS {
        let reason = format!("holds more than {MAX_ITEMS} extensions");
        return Err(root.error(ManifestErrorKind::TooLong, "extension", reason));
    }
    let mut extensions: Vec<Extension> = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let table = item.as_table().ok_or_else(wrong)?;
        let section = Section::new(format!("extension[{index}]"), table);
        let extension = extension::read(&section)?;
        section.finish()?;
        check_unique(&extensions, &extension, index)?;
        extensions.push(extension);
    }
    Ok(extensions)
}

fn check_unique(known: &[Extension], extension: &Extension, index: usize) -> Result<(), ManifestError> {
    let is_ui = extension.kind == ExtensionKind::Ui;
    let is_taken = known
        .iter()
        .any(|other| other.kind == extension.kind && (is_ui || other.name == extension.name));
    if !is_taken {
        return Ok(());
    }
    let reason = format!("a second {} extension named {}", extension.kind, extension.name);
    Err(ManifestError::new(
        ManifestErrorKind::DuplicateExtension,
        format!("extension[{index}]"),
        reason,
    ))
}
