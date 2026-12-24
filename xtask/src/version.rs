//! The workspace version decides what a build announces (A-58), so two
//! checks guard it: a tag names exactly the version, and main stays a
//! pre-release between releases.

/// Fails unless `tag` is `v` followed by `version`.
pub fn release_check(tag: &str, version: &str) -> Result<(), String> {
    let expected = format!("v{version}");
    if tag == expected {
        return Ok(());
    }
    Err(format!(
        "the tag is {tag}, but the workspace version {version} needs {expected}"
    ))
}

/// Fails when `version` has no pre-release part.
pub fn check_version(version: &str) -> Result<(), String> {
    let without_build = version.split('+').next().unwrap_or(version);
    match without_build.split_once('-') {
        Some((_, pre)) if !pre.is_empty() => Ok(()),
        _ => Err(format!(
            "the workspace version {version} has no pre-release part; main and release branches carry the next version with -dev"
        )),
    }
}
