//! What a `{:?}` of the layers writes: keys, variable names, layers and
//! positions, never a value, which is the person's, or `config.toml`'s
//! path, which can name the account (A-76).

use std::fmt;

use super::{ConfigFile, Layers, Origin};

/// The keys it sets and where, never their values or the file's path.
impl fmt::Debug for ConfigFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConfigFile")
            .field("positions", &self.positions)
            .field("not_private", &self.not_private)
            .finish_non_exhaustive()
    }
}

/// The file as its own `Debug` writes it, the variables' names, the flags'
/// keys, and whether a policy is read.
impl fmt::Debug for Layers {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let variables: Vec<&str> = self.environment.iter().map(|(name, _)| name.as_str()).collect();
        let flags: Vec<&str> = self.flags.iter().map(|(key, _)| key.as_str()).collect();
        formatter
            .debug_struct("Layers")
            .field("file", &self.file)
            .field("environment", &variables)
            .field("flags", &flags)
            .field("has_policy", &self.policy.is_some())
            .finish()
    }
}

/// The layer, and a variable's name or a key's position in the file.
impl fmt::Debug for Origin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { at, .. } => formatter
                .debug_struct("File")
                .field("at", at)
                .finish_non_exhaustive(),
            Self::Environment(name) => formatter.debug_tuple("Environment").field(name).finish(),
            Self::Flag => formatter.write_str("Flag"),
            Self::Policy(_) => formatter.write_str("Policy(..)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use bw_core::ports::ManagedPolicy;
    use serde_json::{Map, Value};

    use super::*;

    const SENTINEL: &str = "S3NT1NEL";

    #[test]
    fn a_debug_of_the_layers_writes_no_value_and_no_path() {
        let path = PathBuf::from(format!("/home/{SENTINEL}/config.toml"));
        let mut values = Map::new();
        values.insert(
            "connections.per_job".to_owned(),
            Value::String(SENTINEL.to_owned()),
        );
        let file = ConfigFile {
            path: path.clone(),
            values,
            positions: [("connections.per_job".to_owned(), (2, 1))].into(),
            not_private: None,
        };
        let layers = Layers {
            file: Some(file.clone()),
            environment: vec![("BITWIRE_RETRY_BASE".to_owned(), SENTINEL.into())],
            flags: vec![("retry.cap".to_owned(), SENTINEL.to_owned())],
            policy: Some(ManagedPolicy::default()),
        };
        let origins = [
            Origin::File {
                path,
                at: Some((2, 1)),
            },
            Origin::Environment("BITWIRE_RETRY_BASE".to_owned()),
            Origin::Flag,
            Origin::Policy(format!("/etc/{SENTINEL}/policy.toml")),
        ];

        let mut debugged = vec![format!("{file:?}"), format!("{layers:?}")];
        debugged.extend(origins.iter().map(|origin| format!("{origin:?}")));

        for text in &debugged {
            assert!(
                !text.contains(SENTINEL),
                "a Debug writes a value or a path: {text}"
            );
        }
        assert!(debugged[1].contains("connections.per_job"), "{}", debugged[1]);
        assert!(debugged[1].contains("BITWIRE_RETRY_BASE"), "{}", debugged[1]);
    }
}
