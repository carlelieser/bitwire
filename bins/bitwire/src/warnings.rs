//! The `warning:` and `hint:` lines for what the engine's start left out of
//! the settings (ARCHITECTURE §12.4).

use bw_core::api::settings::StartWarning;

use crate::console::Console;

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
        StartWarning::SettingsPairRefused { keys } => pair(keys).into_iter().collect(),
        StartWarning::ConfigNotPrivate { .. } => Vec::new(),
        StartWarning::BuiltinCategorySetAside { names } => names.iter().map(|name| category(name)).collect(),
    }
}

fn pair(keys: &[String]) -> Option<Said> {
    let first = keys.first()?;
    let hint = format!("set one of them so they fit, for example with 'bitwire config set {first} <value>'.");
    Some(match keys.get(1) {
        Some(second) => Said {
            line: format!("your saved {first} and {second} don't fit together, so bitwire isn't using them"),
            hint,
        },
        None => Said {
            line: format!(
                "your saved {first} doesn't fit with your other settings, so bitwire isn't using it"
            ),
            hint: format!("set it so it fits, for example with 'bitwire config set {first} <value>'."),
        },
    })
}

fn category(name: &str) -> Said {
    Said {
        line: format!(
            "one of your categories is named {name}, like a built-in category, so bitwire isn't using the built-in {name}"
        ),
        hint: "rename yours to use both.".to_owned(),
    }
}
