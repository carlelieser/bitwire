//! The one git question `release-check` asks, kept apart from the rule it
//! feeds so the rule is tested without a repository (A-63).

use std::process::Command;

/// The remote release branches that contain `commit`, as `origin/release/X.Y`.
pub fn release_branches_containing(commit: &str) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args(["for-each-ref", "--contains", commit, "--format=%(refname:short)"])
        .arg("refs/remotes/origin/release")
        .output()
        .map_err(|error| format!("release-check: git did not run: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "release-check: git could not read {commit}: {}",
            reason.trim()
        ));
    }
    let names = String::from_utf8_lossy(&output.stdout);
    Ok(names.lines().map(str::to_owned).collect())
}
