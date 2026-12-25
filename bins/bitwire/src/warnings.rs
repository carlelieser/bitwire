//! What a command says, once, of what the engine's start left out of the
//! settings (FEATURES F-5.2 *Conventions*, ARCHITECTURE §12.4): a
//! `warning:` and its `hint:` on stderr, hidden by `-q`.

use bw_core::api::settings::{PairMember, SettingLayer, SettingSource, StartWarning};

use crate::console::Console;

/// One warning's words: the line and what to do.
struct Said {
    line: String,
    hint: String,
}

pub fn say(console: &mut Console<'_>, warnings: &[StartWarning]) {
    for said in warnings.iter().flat_map(words) {
        console.warning(&said.line, &said.hint);
    }
}

fn words(warning: &StartWarning) -> Vec<Said> {
    match warning {
        StartWarning::SettingsPairRefused { keys, other } => pair(keys, other.as_ref()).into_iter().collect(),
        StartWarning::ConfigNotPrivate { .. } => Vec::new(),
        StartWarning::BuiltinCategorySetAside { names } => names.iter().map(|name| category(name)).collect(),
    }
}

/// Two saved settings that do not fit together; one alone, naming the
/// other and its value, when the other is not the person's saved one.
fn pair(keys: &[String], other: Option<&PairMember>) -> Option<Said> {
    let first = keys.first()?;
    if let Some(second) = keys.get(1) {
        return Some(Said {
            line: format!("your saved {first} and {second} don't fit together, so bitwire isn't using them"),
            hint: format!(
                "set one of them so they fit, for example with 'bitwire config set {first} <value>'."
            ),
        });
    }
    let beside = match other {
        Some(member) => format!(
            "{} ({} from {})",
            member.key,
            member.value,
            origin(&member.source)
        ),
        None => "your other settings".to_owned(),
    };
    Some(Said {
        line: format!("your saved {first} doesn't fit with {beside}, so bitwire isn't using it"),
        hint: format!("set it so it fits, for example with 'bitwire config set {first} <value>'."),
    })
}

/// Where a value comes from: the default, config.toml, the person's
/// organization's settings, or the variable or flag.
fn origin(source: &SettingSource) -> String {
    match (source.layer, &source.origin) {
        (SettingLayer::Default, _) => "the default".to_owned(),
        (SettingLayer::File, _) => "config.toml".to_owned(),
        (SettingLayer::Policy, _) => "your organization's settings".to_owned(),
        (SettingLayer::Stored, _) => "your settings".to_owned(),
        (SettingLayer::Environment | SettingLayer::Flag, Some(name)) => name.clone(),
        (SettingLayer::Environment | SettingLayer::Flag, None) => "the command line".to_owned(),
    }
}

fn category(name: &str) -> Said {
    Said {
        line: format!(
            "one of your categories is named {name}, like a built-in category, so bitwire isn't using the built-in {name}"
        ),
        hint: "rename yours to use both.".to_owned(),
    }
}
