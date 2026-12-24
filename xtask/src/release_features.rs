//! No release build of the desktop shell turns on its test-only
//! `qa-webdriver` feature (ADR-0014): not its default features, and no
//! file that names a release's features (the shell's Tauri configs, the
//! workflows, the scripts `pnpm tauri build` runs, Cargo's config).

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// The feature no release build may hold.
pub const FEATURE: &str = "qa-webdriver";
/// The manifest that defines it, from the root.
pub const SHELL_MANIFEST: &str = "apps/desktop/Cargo.toml";

/// Files that name a release's features: those in `folder` whose name
/// starts with `prefix`, ignoring case, and has one of `extensions`.
struct Place {
    folder: &'static str,
    prefix: &'static str,
    extensions: &'static [&'static str],
}

const PLACES: &[Place] = &[
    // tauri.conf.json, its platform files, tauri.release.conf.json, Tauri.toml.
    Place {
        folder: "apps/desktop",
        prefix: "tauri",
        extensions: &["json", "json5", "toml"],
    },
    Place {
        folder: ".github/workflows",
        prefix: "",
        extensions: &["yml", "yaml"],
    },
    // The scripts `pnpm tauri build` runs.
    Place {
        folder: "",
        prefix: "package",
        extensions: &["json"],
    },
    Place {
        folder: ".cargo",
        prefix: "config",
        extensions: &["toml"],
    },
];

/// A place where a release build would turn the feature on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    /// The shell's default features reach it.
    Default { manifest: PathBuf },
    /// A file that names a release's features names it.
    Named { path: PathBuf, line: usize },
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default { manifest } => write!(
                formatter,
                "{}: its default features turn on {FEATURE}",
                manifest.display()
            ),
            Self::Named { path, line } => write!(
                formatter,
                "{}:{line}: names {FEATURE}, which no release build may turn on",
                path.display()
            ),
        }
    }
}

/// Every place under `root` that would turn the feature on in a release.
pub fn check(root: &Path) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    if default_reaches_feature(&root.join(SHELL_MANIFEST))? {
        findings.push(Finding::Default {
            manifest: PathBuf::from(SHELL_MANIFEST),
        });
    }
    for place in PLACES {
        for path in files(root, place)? {
            let text = read(&path)?;
            let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            let lines = named_lines(&text);
            findings.extend(lines.map(|line| Finding::Named {
                path: relative.clone(),
                line,
            }));
        }
    }
    Ok(findings)
}

/// Whether the manifest's `default` feature turns `FEATURE` on, directly
/// or through the features it turns on.
fn default_reaches_feature(manifest: &Path) -> Result<bool, String> {
    let text = read(manifest)?;
    let parsed: toml::Table =
        toml::from_str(&text).map_err(|error| format!("parse {}: {error}", manifest.display()))?;
    let Some(features) = parsed.get("features").and_then(toml::Value::as_table) else {
        return Ok(false);
    };
    let mut seen: Vec<String> = Vec::new();
    let mut pending = vec!["default".to_owned()];
    while let Some(name) = pending.pop() {
        if name == FEATURE {
            return Ok(true);
        }
        if seen.contains(&name) {
            continue;
        }
        let enabled = features.get(&name).and_then(toml::Value::as_array);
        let names = enabled.into_iter().flatten().filter_map(toml::Value::as_str);
        pending.extend(names.map(str::to_owned));
        seen.push(name);
    }
    Ok(false)
}

/// The numbers, from 1, of the lines of `text` that name `FEATURE`.
fn named_lines(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.lines()
        .enumerate()
        .filter(|(_, line)| line.contains(FEATURE))
        .map(|(index, _)| index + 1)
}

/// The files of `place` under `root`, sorted; none when its folder does
/// not exist.
fn files(root: &Path, place: &Place) -> Result<Vec<PathBuf>, String> {
    let folder = root.join(place.folder);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let failed = |error: std::io::Error| format!("list {}: {error}", folder.display());
    let mut paths = Vec::new();
    for entry in fs::read_dir(&folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.is_file() && is_in_place(&path, place) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

fn is_in_place(path: &Path, place: &Place) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    let has_prefix = name.to_ascii_lowercase().starts_with(place.prefix);
    has_prefix && place.extensions.contains(&extension)
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))
}
