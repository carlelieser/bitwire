use std::collections::BTreeMap;

use bw_core::ports::StateWrite;
use bw_core::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{AppError, Engine};

const CONNECTED_SETTING: &str = "capture.connected";
const BROWSERS: [&str; 7] = [
    "chrome", "edge", "brave", "vivaldi", "opera", "chromium", "firefox",
];
const OTHER_BROWSER: &str = "other";
const MAX_ENTRIES: usize = 16;
const MAX_EXTENSION_ID: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserConnection {
    pub last_at: Timestamp,
    pub extension_id: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    last_at: i64,
    extension_id: String,
}

impl Engine {
    pub async fn note_browser_connected(&self, browser: &str, extension_id: &str) -> Result<(), AppError> {
        if !is_extension_id(extension_id) {
            return Err(AppError::InvalidInput(
                "an extension id is a Chromium extension's id or a Firefox add-on's id".to_owned(),
            ));
        }
        let jobs = &self.core.shared.jobs;
        let held = jobs.hold().await;
        let mut connected = self.browsers_connected().await?;
        let connection = BrowserConnection {
            last_at: jobs.clock.wall(),
            extension_id: extension_id.to_owned(),
        };
        connected.insert(clamped(browser).to_owned(), connection);
        drop_oldest(&mut connected);
        held.commit(vec![connected_write(&connected)]).await
    }

    /// A mark the store cannot read counts as none; the next connection mends it.
    pub async fn browsers_connected(&self) -> Result<BTreeMap<String, BrowserConnection>, AppError> {
        let jobs = &self.core.shared.jobs;
        let Some(stored) = jobs.state.setting(CONNECTED_SETTING).await? else {
            return Ok(BTreeMap::new());
        };
        let Ok(entries) = serde_json::from_str::<BTreeMap<String, Entry>>(&stored) else {
            jobs.warnings.send(format!(
                "{CONNECTED_SETTING} is not a list of browsers and their connections; no browser counts as connected until one connects again"
            ));
            return Ok(BTreeMap::new());
        };
        let connection = |entry: Entry| BrowserConnection {
            last_at: Timestamp(entry.last_at),
            extension_id: entry.extension_id,
        };
        Ok(entries
            .into_iter()
            .map(|(browser, entry)| (browser, connection(entry)))
            .collect())
    }
}

fn clamped(browser: &str) -> &str {
    BROWSERS
        .into_iter()
        .find(|known| *known == browser)
        .unwrap_or(OTHER_BROWSER)
}

fn drop_oldest(connected: &mut BTreeMap<String, BrowserConnection>) {
    while connected.len() > MAX_ENTRIES {
        let oldest = connected.iter().min_by_key(|(_, connection)| connection.last_at);
        let Some((browser, _)) = oldest else {
            return;
        };
        let browser = browser.clone();
        connected.remove(&browser);
    }
}

/// A Chromium extension's id (32 letters `a` to `p`), or a Firefox
/// add-on's as Firefox takes one: a GUID in braces, or `name@domain` of
/// letters, digits, `-`, `.`, and `_`, the name maybe empty, at most 80
/// characters in all.
fn is_extension_id(text: &str) -> bool {
    is_chromium_id(text) || is_gecko_guid(text) || is_gecko_address(text)
}

fn is_chromium_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| (b'a'..=b'p').contains(&byte))
}

fn is_gecko_guid(text: &str) -> bool {
    let Some(inner) = text.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) else {
        return false;
    };
    let groups: Vec<&str> = inner.split('-').collect();
    let lengths: Vec<usize> = groups.iter().map(|group| group.len()).collect();
    let is_hex = groups
        .iter()
        .all(|group| group.bytes().all(|byte| byte.is_ascii_hexdigit()));
    is_hex && lengths == [8, 4, 4, 4, 12]
}

fn is_gecko_address(text: &str) -> bool {
    let Some((name, domain)) = text.split_once('@') else {
        return false;
    };
    let is_part = |part: &str| {
        let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"-._".contains(&byte);
        part.bytes().all(is_allowed)
    };
    let is_sized = text.len() <= MAX_EXTENSION_ID && !domain.is_empty();
    is_sized && is_part(name) && is_part(domain)
}

fn connected_write(connected: &BTreeMap<String, BrowserConnection>) -> StateWrite {
    let entry = |connection: &BrowserConnection| Entry {
        last_at: connection.last_at.0,
        extension_id: connection.extension_id.clone(),
    };
    let entries: BTreeMap<&str, Entry> = connected
        .iter()
        .map(|(browser, connection)| (browser.as_str(), entry(connection)))
        .collect();
    StateWrite::PutSetting {
        key: CONNECTED_SETTING.to_owned(),
        value: serde_json::to_string(&entries).expect("browser connections serialize"),
    }
}
