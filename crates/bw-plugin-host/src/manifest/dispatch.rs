//! What a resolver is offered: URLs by `match`, probed MIME types by
//! `mime`, local files and URL paths by `extensions`, magnet links by
//! `magnet` (PLUGINS §3.1, ARCHITECTURE §6.6).

use bw_core::locator::{Handles, Locator};
use mime::Mime;

use super::error::{ManifestError, ManifestErrorKind};
use super::glob::UrlGlob;
use super::section::Section;

/// The deepest nested resolution a resolver may ask for (PLUGINS §5.2).
pub const MAX_RESOLVE_AGAIN_DEPTH: u8 = 3;
/// The longest file extension, dot included.
const MAX_FILE_EXTENSION_BYTES: usize = 17;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolverDispatch {
    pub matches: Vec<UrlGlob>,
    pub mimes: Vec<Mime>,
    /// Lowercase, each with its leading dot, such as `.nzb`.
    pub file_extensions: Vec<String>,
    pub is_magnet: bool,
    pub resolve_again_depth: u8,
}

impl ResolverDispatch {
    /// How strongly the resolver claims `locator`: `match` globs for a URL,
    /// and `extensions` on its path; `extensions` for a local file;
    /// `magnet = true` for a magnet link. Every claim but a glob that names
    /// a host is `Scheme`, so a built-in for the same input wins.
    pub fn handles(&self, locator: &Locator) -> Handles {
        match locator {
            Locator::Url(url) => {
                let by_glob = self.matches.iter().map(|glob| glob.handles(url)).max();
                let by_extension = self.has_extension(url.path()).then_some(Handles::Scheme);
                by_glob.max(by_extension).unwrap_or(Handles::No)
            }
            Locator::File(path) => match path.to_str() {
                Some(path) if self.has_extension(path) => Handles::Scheme,
                _ => Handles::No,
            },
            Locator::Magnet(_) if self.is_magnet => Handles::Scheme,
            Locator::Magnet(_) => Handles::No,
        }
    }

    pub fn handles_mime(&self, mime: &Mime) -> bool {
        self.mimes
            .iter()
            .any(|own| own.essence_str() == mime.essence_str())
    }

    fn has_extension(&self, path: &str) -> bool {
        let path = path.to_ascii_lowercase();
        self.file_extensions
            .iter()
            .any(|extension| path.ends_with(extension.as_str()))
    }
}

pub(crate) fn read_matches(section: &Section<'_>) -> Result<Vec<UrlGlob>, ManifestError> {
    let globs = section.strings("match")?;
    globs
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            UrlGlob::parse(text).ok_or_else(|| {
                let reason = format!("{text:?} is not a URL glob such as https://example.com/*");
                section.error(ManifestErrorKind::InvalidGlob, &format!("match[{index}]"), reason)
            })
        })
        .collect()
}

pub(crate) fn read_dispatch(section: &Section<'_>) -> Result<ResolverDispatch, ManifestError> {
    let dispatch = ResolverDispatch {
        matches: read_matches(section)?,
        mimes: mimes(section)?,
        file_extensions: file_extensions(section)?,
        is_magnet: section.bool("magnet")?.unwrap_or(false),
        resolve_again_depth: depth(section)?,
    };
    let is_offered = !dispatch.matches.is_empty() || !dispatch.mimes.is_empty();
    if !is_offered && dispatch.file_extensions.is_empty() && !dispatch.is_magnet {
        let reason = "needs at least one of match, mime, extensions, or magnet = true";
        return Err(section.error(ManifestErrorKind::NoDispatch, "kind", reason));
    }
    Ok(dispatch)
}

fn mimes(section: &Section<'_>) -> Result<Vec<Mime>, ManifestError> {
    let texts = section.strings("mime")?;
    texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            text.parse::<Mime>()
                .ok()
                .filter(|mime| mime.params().next().is_none())
                .ok_or_else(|| {
                    let reason = format!("{text:?} is not a media type such as application/x-nzb");
                    section.error(ManifestErrorKind::InvalidMime, &format!("mime[{index}]"), reason)
                })
        })
        .collect()
}

fn file_extensions(section: &Section<'_>) -> Result<Vec<String>, ManifestError> {
    let texts = section.strings("extensions")?;
    texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            let body = text.strip_prefix('.').unwrap_or_default();
            let is_charset = body
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.');
            let is_sized = !body.is_empty() && text.len() <= MAX_FILE_EXTENSION_BYTES;
            if is_charset && is_sized && !body.starts_with('.') {
                return Ok(text.to_ascii_lowercase());
            }
            let reason = format!("{text:?} is not a file extension such as .nzb");
            Err(section.error(
                ManifestErrorKind::InvalidFileExtension,
                &format!("extensions[{index}]"),
                reason,
            ))
        })
        .collect()
}

fn depth(section: &Section<'_>) -> Result<u8, ManifestError> {
    let Some(depth) = section.integer("resolve-again-depth")? else {
        return Ok(1);
    };
    match u8::try_from(depth) {
        Ok(depth) if depth <= MAX_RESOLVE_AGAIN_DEPTH => Ok(depth),
        _ => Err(section.error(
            ManifestErrorKind::AboveMaximum,
            "resolve-again-depth",
            "is not 0 to 3",
        )),
    }
}
