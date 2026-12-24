//! The version of the Windows MSI. WiX versions are numeric, so a
//! pre-release part is mapped to a fourth number; every other bundle keeps
//! the semver string (A-63).

/// The MSI's version when it differs from `version`: `X.Y.Z-rc.N` is
/// `X.Y.Z.N` and `X.Y.Z-dev` is `X.Y.Z.0`. A plain version has none.
pub fn msi_version(version: &str) -> Result<Option<String>, String> {
    let without_build = version.split('+').next().unwrap_or(version);
    let Some((numbers, pre)) = without_build.split_once('-') else {
        return Ok(None);
    };
    let fourth = match pre.strip_prefix("rc.") {
        Some(number) if is_number(number) => number,
        None if pre == "dev" => "0",
        _ => {
            return Err(format!(
                "the version {version} has no MSI version; only -dev and -rc.N do"
            ));
        }
    };
    Ok(Some(format!("{numbers}.{fourth}")))
}

/// The Tauri config that sets the MSI's version, or an empty one.
pub fn wix_config(version: &str) -> Result<String, String> {
    Ok(match msi_version(version)? {
        Some(msi) => format!(r#"{{"bundle":{{"windows":{{"wix":{{"version":"{msi}"}}}}}}}}"#),
        None => "{}".to_owned(),
    })
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}
