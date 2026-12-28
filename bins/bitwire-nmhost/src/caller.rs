//! The caller the browser starts the host with: the Chromium origin, or the
//! Firefox extension id. A caller not on the list, and a run with no such
//! argument, is refused with exit 2.

use std::ffi::OsString;

use bw_integrate::browser::{CHROMIUM_ID, FIREFOX_ID};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub browser: &'static str,
    pub extension_id: &'static str,
}

impl Caller {
    pub fn connect_params(&self) -> Value {
        json!({
            "browser": self.browser,
            "extensionId": self.extension_id,
        })
    }
}

pub fn caller(argv: &[OsString]) -> Option<Caller> {
    let given = argv.get(1)?.to_str()?;
    let origin = format!("chrome-extension://{CHROMIUM_ID}/");
    if given == origin {
        return Some(Caller {
            browser: "chromium",
            extension_id: CHROMIUM_ID,
        });
    }
    if given == FIREFOX_ID {
        return Some(Caller {
            browser: "firefox",
            extension_id: FIREFOX_ID,
        });
    }
    None
}
