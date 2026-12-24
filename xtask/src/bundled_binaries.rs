//! The desktop bundle holds every binary ARCHITECTURE §15 lists: the
//! release workflow builds and stages each, and the release Tauri config
//! names each under `externalBin`.

use std::fmt;
use std::fs;
use std::path::Path;

/// The binaries beside the app in a bundle (ARCHITECTURE §15, *Updates*).
pub const BUNDLED: &[&str] = &["bitwired", "bitwire", "bitwire-nmhost"];

const WORKFLOW: &str = ".github/workflows/release.yml";
const RELEASE_CONFIG: &str = "apps/desktop/tauri.release.conf.json";

/// Where a bundled binary is missing.
#[derive(Debug, PartialEq, Eq)]
pub enum Finding {
    NotBuilt(&'static str),
    NotStaged(&'static str),
    NotInConfig(&'static str),
}

impl fmt::Display for Finding {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotBuilt(bin) => write!(out, "{WORKFLOW}: the build has no `-p {bin}`"),
            Self::NotStaged(bin) => write!(out, "{WORKFLOW}: the staging loop skips `{bin}`"),
            Self::NotInConfig(bin) => {
                write!(out, "{RELEASE_CONFIG}: externalBin has no `binaries/{bin}`")
            }
        }
    }
}

/// The findings for the tree at `root`, none when every binary of
/// [`BUNDLED`] is built, staged and named.
pub fn check(root: &Path) -> Result<Vec<Finding>, String> {
    let workflow = read(root, WORKFLOW)?;
    let config = read(root, RELEASE_CONFIG)?;
    let config: serde_json::Value =
        serde_json::from_str(&config).map_err(|error| format!("{RELEASE_CONFIG}: {error}"))?;
    let named: Vec<&str> = config["bundle"]["externalBin"]
        .as_array()
        .map(|entries| entries.iter().filter_map(|entry| entry.as_str()).collect())
        .unwrap_or_default();
    let built = words_after(&workflow, "--release", "-p");
    let staged = words_after(&workflow, "for bin in", "");
    let mut findings = Vec::new();
    for &bin in BUNDLED {
        if !built.contains(&bin) {
            findings.push(Finding::NotBuilt(bin));
        }
        if !staged.contains(&bin) {
            findings.push(Finding::NotStaged(bin));
        }
        if !named.contains(&format!("binaries/{bin}").as_str()) {
            findings.push(Finding::NotInConfig(bin));
        }
    }
    Ok(findings)
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    fs::read_to_string(root.join(relative)).map_err(|error| format!("{relative}: {error}"))
}

/// The words on the lines holding `anchor`: all of them when `flag` is
/// empty, else those that follow a `flag` word.
fn words_after<'a>(text: &'a str, anchor: &str, flag: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    for line in text.lines().filter(|line| line.contains(anchor)) {
        let words: Vec<&str> = line.split_whitespace().collect();
        for (index, word) in words.iter().enumerate() {
            let follows_flag = index > 0 && words[index - 1] == flag;
            if flag.is_empty() || follows_flag {
                found.push(word.trim_end_matches(';'));
            }
        }
    }
    found
}
