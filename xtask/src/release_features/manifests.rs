//! A dev-dependency's features never reach a release.

use std::fs;
use std::path::{Path, PathBuf};

use super::{Finding, QaFeature, read};

/// The tables of a manifest whose dependencies a release builds.
const RELEASE_TABLES: &[&str] = &["dependencies", "build-dependencies"];

pub(super) fn turned_on_by_dependents(root: &Path, features: &[QaFeature]) -> Result<Vec<Finding>, String> {
    let mut targets = Vec::new();
    for feature in features {
        targets.push((package_name(&root.join(feature.manifest))?, feature.name));
    }
    let mut findings = Vec::new();
    for manifest in workspace_manifests(root)? {
        let table = parse(&manifest)?;
        let relative = manifest.strip_prefix(root).unwrap_or(&manifest).to_path_buf();
        findings.extend(in_manifest(root, &relative, &table, &targets)?);
    }
    Ok(findings)
}

fn in_manifest(
    root: &Path,
    path: &Path,
    manifest: &toml::Table,
    targets: &[(String, &str)],
) -> Result<Vec<Finding>, String> {
    let is_target = |name: &str, feature: &str| {
        targets
            .iter()
            .any(|(crate_name, wanted)| crate_name == name && *wanted == feature)
    };
    let found = |place: String, name: &str, feature: &str| Finding::TurnedOn {
        manifest: path.to_path_buf(),
        place,
        enabled: format!("{name}/{feature}"),
    };
    let mut findings = Vec::new();
    for (place, dependencies) in dependency_tables(manifest) {
        for (key, entry) in dependencies {
            let name = entry_package(entry, root, key)?;
            for feature in strings(entry.get("features")) {
                if is_target(&name, feature) {
                    findings.push(found(format!("[{place}] {key}"), &name, feature));
                }
            }
        }
    }
    let features = manifest.get("features").and_then(toml::Value::as_table);
    for (name, values) in features.into_iter().flatten() {
        for value in strings(Some(values)) {
            let Some((dependency, feature)) = value.split_once('/') else {
                continue;
            };
            let dependency = dependency.trim_end_matches('?');
            let real = feature_dependency_name(manifest, root, dependency)?;
            if is_target(&real, feature) {
                findings.push(found(format!("[features] {name}"), &real, feature));
            }
        }
    }
    Ok(findings)
}

/// The package a dependency entry names, resolving a `workspace = true`
/// entry through the root manifest's shared dependencies.
fn entry_package(entry: &toml::Value, root: &Path, key: &str) -> Result<String, String> {
    let Some(entry) = entry.as_table() else {
        return Ok(key.to_owned());
    };
    if let Some(package) = entry.get("package").and_then(toml::Value::as_str) {
        return Ok(package.to_owned());
    }
    if entry.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
        return workspace_package(root, key);
    }
    Ok(key.to_owned())
}

fn workspace_package(root: &Path, key: &str) -> Result<String, String> {
    let path = root.join("Cargo.toml");
    let parsed = parse(&path)?;
    let entry = parsed
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(toml::Value::as_table)
        .and_then(|dependencies| dependencies.get(key));
    let Some(entry) = entry else {
        return Err(format!("{}: no workspace dependency `{key}`", path.display()));
    };
    Ok(entry
        .as_table()
        .and_then(|entry| entry.get("package"))
        .and_then(toml::Value::as_str)
        .unwrap_or(key)
        .to_owned())
}

/// The package a `[features]` value names, resolving a renamed key through
/// the manifest's dependency tables.
fn feature_dependency_name(manifest: &toml::Table, root: &Path, key: &str) -> Result<String, String> {
    for (_, dependencies) in dependency_tables(manifest) {
        if let Some(entry) = dependencies.get(key) {
            return entry_package(entry, root, key);
        }
    }
    Ok(key.to_owned())
}

/// The non-dev dependency tables of a manifest, by their place: its own,
/// each target's, and the workspace's shared ones.
fn dependency_tables(manifest: &toml::Table) -> Vec<(String, &toml::Table)> {
    let mut tables = Vec::new();
    for name in RELEASE_TABLES {
        tables.extend(table(manifest.get(*name)).map(|found| ((*name).to_owned(), found)));
    }
    for (cfg, target) in table(manifest.get("target")).into_iter().flatten() {
        for name in RELEASE_TABLES {
            let found = table(target.get(*name));
            tables.extend(found.map(|found| (format!("target.{cfg}.{name}"), found)));
        }
    }
    let workspace = table(manifest.get("workspace"));
    let shared = table(workspace.and_then(|workspace| workspace.get("dependencies")));
    tables.extend(shared.map(|found| ("workspace.dependencies".to_owned(), found)));
    tables
}

fn table(value: Option<&toml::Value>) -> Option<&toml::Table> {
    value.and_then(toml::Value::as_table)
}

fn strings(value: Option<&toml::Value>) -> impl Iterator<Item = &str> {
    let values = value.and_then(toml::Value::as_array).into_iter().flatten();
    values.filter_map(toml::Value::as_str)
}

/// The root manifest, then each member's, sorted; a member written as
/// `folder/*` is each folder in it.
fn workspace_manifests(root: &Path) -> Result<Vec<PathBuf>, String> {
    let manifest = root.join("Cargo.toml");
    let parsed = parse(&manifest)?;
    let workspace = parsed.get("workspace").and_then(toml::Value::as_table);
    let members: Vec<&str> = strings(workspace.and_then(|workspace| workspace.get("members"))).collect();
    let mut found = Vec::new();
    for member in members {
        if let Some(folder) = member.strip_suffix("/*") {
            found.extend(manifests_in(&root.join(folder))?);
        } else if member.contains('*') {
            return Err(format!(
                "workspace member `{member}` is a pattern other than `folder/*`"
            ));
        } else {
            let path = root.join(member).join("Cargo.toml");
            if !path.is_file() {
                return Err(format!("workspace member `{member}` has no Cargo.toml"));
            }
            found.push(path);
        }
    }
    found.sort();
    found.dedup();
    Ok([vec![manifest], found].concat())
}

fn manifests_in(folder: &Path) -> Result<Vec<PathBuf>, String> {
    if !folder.is_dir() {
        return Err(format!(
            "workspace member folder {} is not a directory",
            folder.display()
        ));
    }
    let failed = |error: std::io::Error| format!("list {}: {error}", folder.display());
    let mut manifests = Vec::new();
    for entry in fs::read_dir(folder).map_err(failed)? {
        let path = entry.map_err(failed)?.path();
        if !path.is_dir() {
            continue;
        }
        let manifest = path.join("Cargo.toml");
        if !manifest.is_file() {
            return Err(format!("workspace member {} has no Cargo.toml", path.display()));
        }
        manifests.push(manifest);
    }
    Ok(manifests)
}

fn package_name(path: &Path) -> Result<String, String> {
    let parsed = parse(path)?;
    let package = parsed.get("package").and_then(toml::Value::as_table);
    let name = package
        .and_then(|package| package.get("name"))
        .and_then(toml::Value::as_str);
    name.map(str::to_owned)
        .ok_or_else(|| format!("{}: no package name", path.display()))
}

fn parse(path: &Path) -> Result<toml::Table, String> {
    toml::from_str(&read(path)?).map_err(|error| format!("parse {}: {error}", path.display()))
}
