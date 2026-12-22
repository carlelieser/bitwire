use std::io::ErrorKind;
use std::path::PathBuf;

use bw_core::dotted;
use bw_core::ports::{ManagedPolicy, PolicyError, PolicyPort};

/// A TOML file shaped like `config.toml`: the policy of Linux and FreeBSD.
#[derive(Clone, Debug)]
pub struct TomlPolicy {
    path: PathBuf,
}

impl TomlPolicy {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    fn refused(&self, reason: impl ToString) -> PolicyError {
        PolicyError {
            origin: self.path.display().to_string(),
            reason: reason.to_string(),
        }
    }
}

impl PolicyPort for TomlPolicy {
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(self.refused(error)),
        };
        let table: toml::Table = text.parse().map_err(|error| self.refused(error))?;
        let json = serde_json::to_value(table).expect("a TOML table converts to JSON");
        Ok(Some(ManagedPolicy {
            origin: self.path.display().to_string(),
            values: dotted::flatten(json),
            ..ManagedPolicy::default()
        }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn policy_with(text: &str) -> (tempfile::TempDir, TomlPolicy) {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("policy.toml");
        std::fs::write(&path, text).expect("write");
        (folder, TomlPolicy::new(path))
    }

    #[test]
    fn a_missing_file_is_no_policy() {
        let folder = tempfile::tempdir().expect("folder");

        let read = TomlPolicy::new(folder.path().join("policy.toml")).read();

        assert_eq!(read, Ok(None));
    }

    #[test]
    fn tables_and_dotted_keys_read_as_keys_with_the_file_as_origin() {
        let (_folder, policy) = policy_with("[connections]\nper_job = 3\n\n[update]\ncheck = false\n");

        let read = policy.read().expect("read").expect("a policy");

        assert_eq!(read.values["connections.per_job"], json!(3));
        assert_eq!(read.values["update.check"], json!(false));
        assert!(read.origin.ends_with("policy.toml"), "{}", read.origin);
    }

    #[test]
    fn a_file_that_is_not_toml_is_an_error_naming_it() {
        let (_folder, policy) = policy_with("connections = = 3");

        let error = policy.read().expect_err("refused");

        assert!(error.origin.ends_with("policy.toml"), "{error}");
        assert!(!error.reason.is_empty());
    }
}
