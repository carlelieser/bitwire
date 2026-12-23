//! The `[plugin]` table (PLUGINS §3.1).

use bw_core::plugin::PluginId;
use semver::Version;
use url::Url;

use super::error::{ManifestError, ManifestErrorKind};
use super::section::Section;

/// Who the plugin is and what it targets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInfo {
    pub id: PluginId,
    pub name: String,
    pub version: Version,
    pub description: Option<String>,
    pub authors: Vec<String>,
    pub license: Option<String>,
    pub homepage: Option<Url>,
    /// The `bitwire:plugin` version the component targets; gates instantiation.
    pub api: Version,
    /// The oldest engine that may install it.
    pub min_engine: Version,
}

pub(crate) fn read(section: &Section<'_>) -> Result<PluginInfo, ManifestError> {
    let id = section.required_string("id")?;
    let id: PluginId = id
        .parse()
        .map_err(|_| section.error(ManifestErrorKind::InvalidId, "id", "is not a reverse-DNS id"))?;
    let name = section.required_string("name")?;
    if name.trim().is_empty() {
        return Err(section.error(ManifestErrorKind::MissingKey, "name", "is empty"));
    }
    Ok(PluginInfo {
        id,
        name: name.to_owned(),
        version: version(section, "version")?,
        description: section.string("description")?.map(str::to_owned),
        authors: section
            .strings("authors")?
            .into_iter()
            .map(str::to_owned)
            .collect(),
        license: section.string("license")?.map(str::to_owned),
        homepage: homepage(section)?,
        api: version(section, "api")?,
        min_engine: version(section, "min-engine")?,
    })
}

fn version(section: &Section<'_>, key: &str) -> Result<Version, ManifestError> {
    let text = section.required_string(key)?;
    Version::parse(text).map_err(|_| {
        section.error(
            ManifestErrorKind::InvalidVersion,
            key,
            "is not a semantic version",
        )
    })
}

fn homepage(section: &Section<'_>) -> Result<Option<Url>, ManifestError> {
    let Some(text) = section.string("homepage")? else {
        return Ok(None);
    };
    let url = Url::parse(text)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"));
    url.map(Some).ok_or_else(|| {
        section.error(
            ManifestErrorKind::InvalidUrl,
            "homepage",
            "is not an http or https URL",
        )
    })
}
