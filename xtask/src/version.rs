//! The workspace version decides what a build announces (A-58), so two
//! checks guard it: a tag names exactly the version, and main stays a
//! pre-release between releases.

/// Fails unless `tag` is `v` followed by `version`, and the tagged commit is
/// on the release branch of that version. `branches` are the remote branches
/// that contain the tagged commit (A-63).
pub fn release_check(tag: &str, version: &str, branches: &[String]) -> Result<(), String> {
    let expected = format!("v{version}");
    if tag != expected {
        return Err(format!(
            "the tag is {tag}, but the workspace version {version} needs {expected}"
        ));
    }
    let branch = release_branch(version)?;
    if branches.contains(&branch) {
        return Ok(());
    }
    Err(format!(
        "the commit of {tag} is not on {branch}; a release is made from its release branch"
    ))
}

/// The remote branch a release of `version` is cut on: `origin/release/X.Y`.
pub fn release_branch(version: &str) -> Result<String, String> {
    let numbers = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = numbers.split('.');
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) if !major.is_empty() && !minor.is_empty() => {
            Ok(format!("origin/release/{major}.{minor}"))
        }
        _ => Err(format!(
            "the workspace version {version} has no major and minor part"
        )),
    }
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
