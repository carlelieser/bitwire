use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::folder_rule::FolderRule;
use crate::limit_rules::LimitRule;
use crate::locator::LocatorRule;
use crate::retention::RetentionRule;

/// The rule a refused value broke (`data.rule`), told apart by its `name`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RefusedRule {
    Limit(LimitRule),
    Retention(RetentionRule),
    Locator(LocatorRule),
    Folder(FolderRule),
}

impl From<FolderRule> for RefusedRule {
    fn from(rule: FolderRule) -> Self {
        Self::Folder(rule)
    }
}

impl From<LimitRule> for RefusedRule {
    fn from(rule: LimitRule) -> Self {
        Self::Limit(rule)
    }
}

impl From<LocatorRule> for RefusedRule {
    fn from(rule: LocatorRule) -> Self {
        Self::Locator(rule)
    }
}

impl From<RetentionRule> for RefusedRule {
    fn from(rule: RetentionRule) -> Self {
        Self::Retention(rule)
    }
}
