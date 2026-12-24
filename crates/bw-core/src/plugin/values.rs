//! What a job's add sent for its plugins (PLUGINS §7.5 "The add dialog"):
//! the add dialog's answers by resolver and the options of its steps by
//! step, each keyed `plugin:<id>/<name>`. They are secret-class: stored
//! sealed with the request context, never logged, shown, or sent to a site.

use std::str::FromStr;

use super::{ExtensionName, PluginId};
use crate::request::Secret;

/// One extension's values: each field's id and its value as the WIT's
/// string pairs carry it (a string itself, anything else its JSON text).
pub type FieldPairs = Vec<(String, Secret)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginValues {
    /// The add dialog's answers, by resolver. Only the resolver a job's
    /// probe selects reads its own (PLUGINS §5.2 "Answers").
    pub answers: Vec<(String, FieldPairs)>,
    /// Options for the job's steps, by step: the entry's own, then the
    /// call's for its `batch` steps.
    pub step_options: Vec<(String, FieldPairs)>,
}

impl PluginValues {
    pub fn is_empty(&self) -> bool {
        self.answers.is_empty() && self.step_options.is_empty()
    }

    /// The add dialog's answers for `resolver`, and none for another.
    pub fn answers_for(&self, resolver: &str) -> FieldPairs {
        of(&self.answers, resolver)
    }

    /// The options sent for `step`, which lay over its rule's own.
    pub fn step_options_for(&self, step: &str) -> FieldPairs {
        of(&self.step_options, step)
    }

    /// The bytes of every key and value, to size the sealed buffer.
    pub fn byte_len(&self) -> usize {
        let pairs = |list: &[(String, FieldPairs)]| -> usize {
            list.iter()
                .map(|(key, fields)| {
                    let values: usize = fields
                        .iter()
                        .map(|(id, value)| id.len() + value.expose().len())
                        .sum();
                    key.len() + values
                })
                .sum()
        };
        pairs(&self.answers) + pairs(&self.step_options)
    }
}

/// The first values keyed by `extension`.
fn of(list: &[(String, FieldPairs)], extension: &str) -> FieldPairs {
    list.iter()
        .find(|(key, _)| key == extension)
        .map(|(_, fields)| fields.clone())
        .unwrap_or_default()
}

/// Whether `key` names an extension in full, `plugin:<id>/<name>`, by the
/// grammar of PLUGINS §3.1.
pub fn is_extension_key(key: &str) -> bool {
    let Some((id, name)) = key.strip_prefix("plugin:").and_then(|rest| rest.split_once('/')) else {
        return false;
    };
    PluginId::from_str(id).is_ok() && ExtensionName::from_str(name).is_ok()
}
