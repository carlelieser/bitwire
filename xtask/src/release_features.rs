//! No release build turns on a QA-only feature (ADR-0014): not through
//! its crate's default features, and not named in a file that names a
//! release's features (the shell's configs, any workflow, the scripts
//! `pnpm tauri build` runs, Cargo's config, or a file one of those passes
//! with `--config`).

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// A QA-only feature: the crate that defines it, what in a source file
/// would turn it on, and what in a built binary would show it is in.
#[derive(Clone, Copy, Debug)]
pub struct QaFeature {
    pub name: &'static str,
    /// The manifest that defines it, from the root.
    pub manifest: &'static str,
    pub source_patterns: &'static [&'static str],
    /// For the scan of a built release binary (A-119 Q2).
    pub binary_markers: &'static [&'static str],
}

/// Every QA-only feature.
pub const QA_FEATURES: &[QaFeature] = &[QaFeature {
    name: "qa-webdriver",
    manifest: "apps/desktop/Cargo.toml",
    source_patterns: &["qa-webdriver"],
    binary_markers: &[
        "tauri-plugin-wdio-webdriver",
        "tauri-plugin-webdriver is ready",
        "/wdio/eval",
    ],
}];

/// Turns on every feature, the QA-only ones with them.
const EVERY_FEATURE: &str = "all-features";

/// The flags that pass a Tauri config file to `tauri build`.
const CONFIG_FLAGS: &[&str] = &["--config", "-c"];

/// Files that name a release's features: those in `folder` that `pick`
/// takes.
struct Place {
    folder: &'static str,
    pick: Pick,
}

enum Pick {
    /// Files with one of `extensions`, ignoring case, except those named
    /// in `except`.
    Extensions {
        extensions: &'static [&'static str],
        except: &'static [&'static str],
    },
    /// Files with one of these names.
    Names(&'static [&'static str]),
}

impl Place {
    fn holds(&self, path: &Path) -> bool {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        match self.pick {
            Pick::Extensions { extensions, except } => {
                let extension = path.extension().and_then(|extension| extension.to_str());
                let is_listed = extension.is_some_and(|extension| {
                    extensions
                        .iter()
                        .any(|known| known.eq_ignore_ascii_case(extension))
                });
                is_listed && !except.iter().any(|excepted| excepted.eq_ignore_ascii_case(name))
            }
            Pick::Names(names) => names.contains(&name),
        }
    }
}

const PLACES: &[Place] = &[
    // The shell's Tauri configs, under any name; its manifest is read as a
    // manifest instead.
    Place {
        folder: "apps/desktop",
        pick: Pick::Extensions {
            extensions: &["json", "json5", "toml"],
            except: &["Cargo.toml"],
        },
    },
    // Every workflow: none may name a QA feature (A-119 Q4).
    Place {
        folder: ".github/workflows",
        pick: Pick::Extensions {
            extensions: &["yml", "yaml"],
            except: &[],
        },
    },
    // The scripts `pnpm tauri build` runs.
    Place {
        folder: "",
        pick: Pick::Names(&["package.json"]),
    },
    Place {
        folder: ".cargo",
        pick: Pick::Names(&["config.toml", "config"]),
    },
];

/// A place where a release build would turn a QA feature on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    /// The crate's default features reach it.
    Default {
        manifest: PathBuf,
        feature: &'static str,
    },
    /// A file that names a release's features holds `pattern`.
    Named {
        path: PathBuf,
        line: usize,
        pattern: &'static str,
    },
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default { manifest, feature } => write!(
                formatter,
                "{}: its default features turn on {feature}",
                manifest.display()
            ),
            Self::Named { path, line, pattern } => write!(
                formatter,
                "{}:{line}: names `{pattern}`; no release build may turn on a QA feature",
                path.display()
            ),
        }
    }
}

/// Every place under `root` that would turn on one of `features` in a
/// release.
pub fn check(root: &Path, features: &[QaFeature]) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    for feature in features {
        if default_reaches(&root.join(feature.manifest), feature.name)? {
            findings.push(Finding::Default {
                manifest: PathBuf::from(feature.manifest),
                feature: feature.name,
            });
        }
    }
    let patterns: Vec<&'static str> = features
        .iter()
        .flat_map(|feature| feature.source_patterns.iter().copied())
        .chain([EVERY_FEATURE])
        .collect();
    for path in release_files(root)? {
        let text = read(&path)?;
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        findings.extend(named_in(&text, &patterns).map(|(line, pattern)| Finding::Named {
            path: relative.clone(),
            line,
            pattern,
        }));
    }
    Ok(findings)
}

/// Each line of `text`, from 1, with each of `patterns` it holds.
fn named_in<'a>(
    text: &'a str,
    patterns: &'a [&'static str],
) -> impl Iterator<Item = (usize, &'static str)> + 'a {
    text.lines().enumerate().flat_map(move |(index, line)| {
        let held = patterns.iter().filter(move |pattern| line.contains(**pattern));
        held.map(move |pattern| (index + 1, *pattern))
    })
}

/// The files of every place, in order, then the files those pass with
/// `--config` that no place holds, sorted.
fn release_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for place in PLACES {
        files.extend(place_files(root, place)?);
    }
    let mut passed = Vec::new();
    for file in files.iter().filter(|file| can_pass_config(file)) {
        for named in config_arguments(&read(file)?) {
            let path = root.join(named);
            let is_new = !files.contains(&path) && !passed.contains(&path);
            if is_new && path.is_file() {
                passed.push(path);
            }
        }
    }
    passed.sort();
    files.extend(passed);
    Ok(files)
}

/// Whether `file` runs commands that may pass a config: a workflow or
/// the root `package.json`.
fn can_pass_config(file: &Path) -> bool {
    let is_script = has_name(file, "package.json");
    is_script
        || file
            .parent()
            .is_some_and(|folder| folder.ends_with(".github/workflows"))
}

/// The word after each `--config` or `-c` in `text`, with or without `=`.
fn config_arguments(text: &str) -> Vec<String> {
    let words: Vec<&str> = text
        .split(|character: char| character.is_whitespace() || "\"'()=,;[]".contains(character))
        .filter(|word| !word.is_empty())
        .collect();
    let pairs = words.windows(2).filter(|pair| CONFIG_FLAGS.contains(&pair[0]));
    pairs.map(|pair| pair[1].to_owned()).collect()
}

/// The files of `place` under `root`, sorted; none when its folder does
/// not exist.
fn place_files(root: &Path, place: &Place) -> Result<Vec<PathBuf>, String> {
    let folder = root.join(place.folder);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let failed = |error: std::io::Error| format!("list {}: {error}", folder.display());
    let mut paths = Vec::new();
    for entry in fs::read_dir(&folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if path.is_file() && place.holds(&path) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

/// Whether the manifest's `default` feature turns `feature` on, directly
/// or through the features it turns on.
fn default_reaches(manifest: &Path, feature: &str) -> Result<bool, String> {
    let text = read(manifest)?;
    let parsed: toml::Table =
        toml::from_str(&text).map_err(|error| format!("parse {}: {error}", manifest.display()))?;
    let Some(table) = parsed.get("features").and_then(toml::Value::as_table) else {
        return Ok(false);
    };
    let mut seen: Vec<String> = Vec::new();
    let mut pending = vec!["default".to_owned()];
    while let Some(name) = pending.pop() {
        if name == feature {
            return Ok(true);
        }
        if seen.contains(&name) {
            continue;
        }
        let enabled = table.get(&name).and_then(toml::Value::as_array);
        let names = enabled.into_iter().flatten().filter_map(toml::Value::as_str);
        pending.extend(names.map(str::to_owned));
        seen.push(name);
    }
    Ok(false)
}

fn has_name(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|file| file == name)
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))
}
