//! The update feeds the desktop app reads (ARCHITECTURE §15 "Updates"): one
//! file per channel, naming each platform's package and its signature.

use std::path::Path;

use serde_json::{Map, Value, json};

/// A package's file name and the content of its `.sig` file.
pub struct Package {
    pub name: String,
    pub signature: String,
}

/// File name endings, with the system and package kind they stand for.
const KINDS: [(&str, &str, &str); 6] = [
    (".app.tar.gz", "darwin", "app"),
    ("-setup.exe", "windows", "nsis"),
    (".msi", "windows", "msi"),
    (".AppImage", "linux", "appimage"),
    (".deb", "linux", "deb"),
    (".rpm", "linux", "rpm"),
];
/// How the packagers spell each architecture.
const ARCHITECTURES: [(&str, &str); 5] = [
    ("aarch64", "aarch64"),
    ("arm64", "aarch64"),
    ("x86_64", "x86_64"),
    ("amd64", "x86_64"),
    ("x64", "x86_64"),
];

/// The feeds that offer `version`: everyone on beta gets a stable release
/// too, so it never falls behind.
pub fn channels(version: &str) -> &'static [&'static str] {
    let without_build = version.split('+').next().unwrap_or(version);
    if without_build.contains('-') {
        &["beta"]
    } else {
        &["stable", "beta"]
    }
}

/// The feed for `packages`, which are downloaded from under `url`.
pub fn feed(version: &str, url: &str, packages: &[Package]) -> Result<Value, String> {
    let mut platforms = Map::new();
    for package in packages {
        let name = &package.name;
        let platform = platform(name).ok_or_else(|| format!("{name} names no known platform"))?;
        let entry = json!({ "url": format!("{url}/{name}"), "signature": package.signature.trim() });
        if platforms.insert(platform.clone(), entry).is_some() {
            return Err(format!("{name} is a second package for {platform}"));
        }
    }
    if platforms.is_empty() {
        return Err("there are no signed packages".into());
    }
    Ok(json!({ "version": version, "platforms": platforms }))
}

/// Every package in `folder` that has a signature beside it.
pub fn signed_packages(folder: &Path) -> std::io::Result<Vec<Package>> {
    let mut packages = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some(name) = file.strip_suffix(".sig") {
            packages.push(Package {
                name: name.to_owned(),
                signature: std::fs::read_to_string(&path)?,
            });
        }
    }
    Ok(packages)
}

/// The updater's name for the platform, such as `darwin-aarch64-app`.
fn platform(name: &str) -> Option<String> {
    let (_, system, kind) = KINDS.iter().find(|(ending, ..)| name.ends_with(ending))?;
    let (_, architecture) = ARCHITECTURES
        .iter()
        .find(|(spelling, _)| name.contains(spelling))?;
    Some(format!("{system}-{architecture}-{kind}"))
}
