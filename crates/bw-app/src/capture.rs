//! Which browsers' extensions have connected to this engine: the engine
//! mark `capture.connected`, each browser id with the wall time of its last
//! connection, which the welcome flow's browser step reads (FEATURES F-5.1).

use std::collections::BTreeMap;

use bw_core::ports::StateWrite;
use bw_core::time::Timestamp;

use crate::{AppError, Engine};

const CONNECTED_SETTING: &str = "capture.connected";
/// The longest browser id, in characters.
const MAX_BROWSER_ID: usize = 64;

impl Engine {
    /// Records that the extension in `browser` connected now, replacing
    /// that browser's last time and keeping every other browser's.
    pub async fn note_browser_connected(&self, browser: &str) -> Result<(), AppError> {
        if !is_browser_id(browser) {
            return Err(AppError::InvalidInput(format!(
                "a browser id is 1 to {MAX_BROWSER_ID} lowercase letters, digits, '.', '-', or '_'"
            )));
        }
        let jobs = &self.core.shared.jobs;
        let held = jobs.hold().await;
        let mut connected = self.browsers_connected().await?;
        connected.insert(browser.to_owned(), jobs.clock.wall());
        held.commit(vec![connected_write(&connected)]).await
    }

    /// Each browser whose extension has connected to this engine, by id,
    /// with when it last did. A mark the store cannot read counts as none,
    /// which the engine log reports; the next connection mends it.
    pub async fn browsers_connected(&self) -> Result<BTreeMap<String, Timestamp>, AppError> {
        let jobs = &self.core.shared.jobs;
        let Some(stored) = jobs.state.setting(CONNECTED_SETTING).await? else {
            return Ok(BTreeMap::new());
        };
        let Ok(seconds) = serde_json::from_str::<BTreeMap<String, i64>>(&stored) else {
            let _ = jobs.warnings.send(format!(
                "{CONNECTED_SETTING} is not a list of browsers and their times; no browser counts as connected until one connects again"
            ));
            return Ok(BTreeMap::new());
        };
        Ok(seconds.into_iter().map(|(id, at)| (id, Timestamp(at))).collect())
    }
}

fn is_browser_id(text: &str) -> bool {
    let is_allowed = |character: char| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || "._-".contains(character)
    };
    let length = text.chars().count();
    (1..=MAX_BROWSER_ID).contains(&length) && text.chars().all(is_allowed)
}

fn connected_write(connected: &BTreeMap<String, Timestamp>) -> StateWrite {
    let seconds: BTreeMap<&str, i64> = connected.iter().map(|(id, at)| (id.as_str(), at.0)).collect();
    StateWrite::PutSetting {
        key: CONNECTED_SETTING.to_owned(),
        value: serde_json::to_string(&seconds).expect("browser times serialize"),
    }
}
