use std::io::ErrorKind;
use std::path::PathBuf;

use bw_core::dotted;
use bw_core::ports::{ManagedPolicy, PolicyError, PolicyPort};
use serde_json::{Map, Number, Value};

/// The managed preferences file of the desktop app's domain: the policy of
/// macOS. Nested dictionaries read as dotted keys.
#[derive(Clone, Debug)]
pub struct PlistPolicy {
    path: PathBuf,
}

impl PlistPolicy {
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

impl PolicyPort for PlistPolicy {
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError> {
        let value = match plist::Value::from_file(&self.path) {
            Ok(value) => value,
            Err(error) if is_missing(&error) => return Ok(None),
            Err(error) => return Err(self.refused(error)),
        };
        let json = to_json(value).map_err(|reason| self.refused(reason))?;
        Ok(Some(ManagedPolicy {
            origin: self.path.display().to_string(),
            values: dotted::flatten(json),
            ..ManagedPolicy::default()
        }))
    }
}

fn is_missing(error: &plist::Error) -> bool {
    error.as_io().is_some_and(|io| io.kind() == ErrorKind::NotFound)
}

fn to_json(value: plist::Value) -> Result<Value, String> {
    Ok(match value {
        plist::Value::Boolean(flag) => Value::Bool(flag),
        plist::Value::String(text) => Value::String(text),
        plist::Value::Integer(number) => number_value(number)?,
        plist::Value::Real(number) => Number::from_f64(number)
            .map(Value::Number)
            .ok_or("holds a number that is not finite")?,
        plist::Value::Array(items) => Value::Array(items.into_iter().map(to_json).collect::<Result<_, _>>()?),
        plist::Value::Dictionary(entries) => {
            let mut map = Map::new();
            for (name, entry) in entries {
                map.insert(name, to_json(entry)?);
            }
            Value::Object(map)
        }
        _ => return Err("holds a date or data, which no setting takes".to_owned()),
    })
}

fn number_value(number: plist::Integer) -> Result<Value, String> {
    if let Some(unsigned) = number.as_unsigned() {
        return Ok(Value::from(unsigned));
    }
    number
        .as_signed()
        .map(Value::from)
        .ok_or_else(|| "holds a number out of range".to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn write(folder: &tempfile::TempDir, value: plist::Value, binary: bool) -> PlistPolicy {
        let path = folder.path().join("managed.plist");
        match binary {
            true => value.to_file_binary(&path),
            false => value.to_file_xml(&path),
        }
        .expect("write");
        PlistPolicy::new(path)
    }

    fn dictionary() -> plist::Value {
        plist::Value::Dictionary(
            [
                (
                    "connections".to_owned(),
                    plist::Value::Dictionary(
                        [("per_job".to_owned(), plist::Value::Integer(3.into()))]
                            .into_iter()
                            .collect(),
                    ),
                ),
                ("update.check".to_owned(), plist::Value::Boolean(false)),
                (
                    "clipboard.extensions".to_owned(),
                    plist::Value::Array(vec![plist::Value::String("iso".to_owned())]),
                ),
            ]
            .into_iter()
            .collect(),
        )
    }

    #[test]
    fn a_missing_file_is_no_policy() {
        let folder = tempfile::tempdir().expect("folder");

        let read = PlistPolicy::new(folder.path().join("none.plist")).read();

        assert_eq!(read, Ok(None));
    }

    #[test]
    fn xml_and_binary_files_read_as_dotted_keys() {
        for binary in [false, true] {
            let folder = tempfile::tempdir().expect("folder");

            let read = write(&folder, dictionary(), binary)
                .read()
                .expect("read")
                .expect("a policy");

            assert_eq!(read.values["connections.per_job"], json!(3), "binary: {binary}");
            assert_eq!(read.values["update.check"], json!(false));
            assert_eq!(read.values["clipboard.extensions"], json!(["iso"]));
        }
    }

    #[test]
    fn a_file_that_is_not_a_plist_is_an_error_naming_it() {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("managed.plist");
        std::fs::write(&path, "not a plist").expect("write");

        let error = PlistPolicy::new(path).read().expect_err("refused");

        assert!(error.origin.ends_with("managed.plist"), "{error}");
    }

    #[test]
    fn a_date_is_refused_since_no_setting_takes_one() {
        let folder = tempfile::tempdir().expect("folder");
        let date = plist::Date::from_xml_format("2026-01-01T00:00:00Z").expect("date");
        let dictionary = plist::Value::Dictionary(
            [("update.check".to_owned(), plist::Value::Date(date))]
                .into_iter()
                .collect(),
        );

        let error = write(&folder, dictionary, false).read().expect_err("refused");

        assert!(error.reason.contains("date"), "{error}");
    }
}
