//! Secret: stored sealed, never logged, shown, or sent to a site.

use std::str::FromStr;

use super::{ExtensionName, PluginId};
use crate::request::Secret;

pub type FieldPairs = Vec<(String, Secret)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginValues {
    pub answers: Vec<(String, FieldPairs)>,
    pub step_options: Vec<(String, FieldPairs)>,
}

impl PluginValues {
    pub fn is_empty(&self) -> bool {
        self.answers.is_empty() && self.step_options.is_empty()
    }

    pub fn answers_for(&self, resolver: &str) -> FieldPairs {
        of(&self.answers, resolver)
    }

    pub fn step_options_for(&self, step: &str) -> FieldPairs {
        of(&self.step_options, step)
    }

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

fn of(list: &[(String, FieldPairs)], extension: &str) -> FieldPairs {
    list.iter()
        .find(|(key, _)| key == extension)
        .map(|(_, fields)| fields.clone())
        .unwrap_or_default()
}

pub fn is_extension_key(key: &str) -> bool {
    let Some((id, name)) = key.strip_prefix("plugin:").and_then(|rest| rest.split_once('/')) else {
        return false;
    };
    PluginId::from_str(id).is_ok() && ExtensionName::from_str(name).is_ok()
}
