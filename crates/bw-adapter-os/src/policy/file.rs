use std::io::ErrorKind;
use std::path::PathBuf;

use bw_core::dotted;
use bw_core::ports::{ManagedPolicy, PolicyError, PolicyPort};
use bw_core::text_position::line_and_column;

/// Why a file that TOML must be written in UTF-8 is not TOML.
const NOT_UTF8: &str = "not UTF-8";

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

    /// `bytes` as a TOML table, or where they stop being one and the kind
    /// of fault; never the parser error's `Display`, which quotes the line,
    /// as an administrator's file can hold a proxy's credentials (A-150).
    fn table(&self, bytes: &[u8]) -> Result<toml::Table, PolicyError> {
        let text = std::str::from_utf8(bytes).map_err(|error| {
            let valid = &bytes[..error.valid_up_to()];
            let before = std::str::from_utf8(valid).expect("the bytes before the first bad one are UTF-8");
            self.stopped(before, Some(before.len()), NOT_UTF8)
        })?;
        text.parse().map_err(|error: toml::de::Error| {
            self.stopped(text, error.span().map(|span| span.start), error.message())
        })
    }

    /// The refusal of a file that stops being TOML at the byte `at` of
    /// `text`, for the reason `kind`, which quotes none of it.
    fn stopped(&self, text: &str, at: Option<usize>, kind: &str) -> PolicyError {
        match at.map(|at| line_and_column(text, at)) {
            Some((line, column)) => self.refused(format!("line {line}, column {column}: {kind}")),
            None => self.refused(kind),
        }
    }
}

impl PolicyPort for TomlPolicy {
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(self.refused(error)),
        };
        let table = self.table(&bytes)?;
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

    /// A value an administrator's file can hold: a proxy's password or host.
    const SECRET: &str = "S3CR3T";

    /// `error` names `policy.toml`, the line `line`, a column and `kind`,
    /// in its `Display` and its `Debug`, and quotes none of the file.
    fn assert_named_never_quoted(error: &PolicyError, line: usize, kind: &str) {
        for shown in [error.to_string(), format!("{error:?}")] {
            assert!(!shown.contains(SECRET), "the file is quoted: {shown}");
        }
        assert!(error.origin.ends_with("policy.toml"), "{error}");
        let at = format!("line {line}, column ");
        assert!(error.reason.starts_with(&at), "{error}");
        assert!(error.reason.ends_with(&format!(": {kind}")), "{error}");
    }

    /// The parser's own words for why `text` is not TOML.
    fn kind_of(text: &str) -> String {
        let error = text.parse::<toml::Table>().expect_err("not TOML");
        error.message().to_owned()
    }

    #[test]
    fn a_bad_line_is_named_by_line_column_and_kind_never_quoted() {
        let text = format!(
            "[proxy]\nurl = \"http://al:{SECRET}@{SECRET}.example\" {SECRET}\nhost = \"{SECRET}.example\"\n"
        );
        let (_folder, policy) = policy_with(&text);

        let error = policy.read().expect_err("refused");

        assert_named_never_quoted(&error, 2, &kind_of(&text));
    }

    #[test]
    fn a_bad_value_over_several_lines_is_named_never_quoted() {
        let text = format!("[proxy]\nurl = \"\"\"{SECRET}\n{SECRET}\n\"\"\" {SECRET}\nhost = \"{SECRET}\"\n");
        let (_folder, policy) = policy_with(&text);

        let error = policy.read().expect_err("refused");

        assert_named_never_quoted(&error, 4, &kind_of(&text));
    }

    /// Older toml lines quoted a key in their messages; a secret typed where
    /// a key goes is quoted by none of these refusals.
    #[test]
    fn a_secret_where_a_key_goes_is_never_quoted() {
        for (text, line) in [
            (format!("[proxy]\n{SECRET}\n"), 2),
            (format!("[proxy]\n{SECRET} = 1\n{SECRET} = 2\n"), 3),
            (format!("[proxy]\npass {SECRET} = 1\n"), 2),
        ] {
            let (_folder, policy) = policy_with(&text);

            let error = policy.read().expect_err("refused");

            assert_named_never_quoted(&error, line, &kind_of(&text));
        }
    }

    #[test]
    fn a_very_long_bad_line_is_named_never_quoted() {
        let text = format!("[proxy]\nurl = {}\n", SECRET.repeat(20_000));
        let (_folder, policy) = policy_with(&text);

        let error = policy.read().expect_err("refused");

        assert_named_never_quoted(&error, 2, &kind_of(&text));
        assert!(error.to_string().len() < 300, "{error}");
    }

    #[test]
    fn a_line_that_is_not_utf8_is_named_by_line_and_column_never_quoted() {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("policy.toml");
        let mut bytes = format!("[proxy]\nurl = \"{SECRET}").into_bytes();
        bytes.extend([0xff, 0xfe]);
        bytes.extend(format!("{SECRET}\"\nhost = \"{SECRET}\"\n").bytes());
        std::fs::write(&path, bytes).expect("write");

        let error = TomlPolicy::new(path).read().expect_err("refused");

        assert_named_never_quoted(&error, 2, "not UTF-8");
        assert!(error.reason.starts_with("line 2, column 14: "), "{error}");
    }
}
