//! Which events notify, what each notification says and does, and which
//! notifications the shell remembers until they are answered (FEATURES
//! F-1.2, §5 "Job list", "Add dialog" and "Settings").

#[path = "../stop/clock.rs"]
mod clock;

mod activation;
mod alerts;
mod carried;
mod carried_answers;
mod center;
mod held;
#[cfg(target_os = "macos")]
mod macos;
mod notifier;
mod registration;
mod shown;
mod sweeps;
mod toast;
mod unwind;
mod wording;

use bw_core::api::job::JobView;
use serde_json::json;

/// A job named `name` in `state`, with the other fields a job always has.
pub fn job(name: &str, state: &str) -> JobView {
    serde_json::from_value(json!({
        "id": format!("id-{name}"), "queue": "q1", "name": name, "input": format!("https://a.example/{name}"),
        "state": state, "completedBytes": 0, "createdAt": 0, "conflict": "rename",
        "category": "other", "isCategoryChosen": false,
    }))
    .expect("a job")
}
