//! Kept apart from the rule it feeds so the rule is tested without a repository.

use std::process::Command;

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
