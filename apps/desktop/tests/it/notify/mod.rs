//! Which events notify, what each notification says and does, and which
//! notifications the shell remembers until they are answered.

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

use bitwire_desktop::notify::content::Content;
use bitwire_desktop::notify::wording as words;
use bw_core::api::job::JobView;
use serde_json::json;

pub fn job(name: &str, state: &str) -> JobView {
    serde_json::from_value(json!({
        "id": format!("id-{name}"), "queue": "q1", "name": name, "input": format!("https://a.example/{name}"),
        "state": state, "completedBytes": 0, "createdAt": 0, "conflict": "rename",
        "category": "other", "isCategoryChosen": false,
    }))
    .expect("a job")
}

pub fn finished(job: &JobView) -> Content {
    words::finished(&job.id, &job.name)
}

pub fn failed(job: &JobView) -> Content {
    words::failed(&job.id, &job.name, job.error.as_ref())
}
