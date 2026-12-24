//! The sections of `show`: Overview, Sources, Connections, Checksums,
//! Request, and Log. Secret values never reach the view, so none is masked
//! here: headers and cookies show their names, credentials their scheme.

use bw_core::api::job::JobView;

use super::log::{self, Extent};
use crate::clock::utc;
use crate::state::StateName;
use crate::units::iec;

/// What the job's own fields do not say.
pub struct Context {
    /// The id as printed.
    pub id: String,
    pub queue: String,
}

pub fn text(job: &JobView, context: &Context, extent: Extent) -> String {
    let sections = [
        ("Overview", overview(job, context)),
        ("Sources", vec![job.input.clone()]),
        ("Connections", connections(job)),
        ("Checksums", checksums(job)),
        ("Request", request(job)),
        ("Log", log::lines(job, extent)),
    ];
    let shown: Vec<String> = sections
        .into_iter()
        .map(|(title, lines)| format!("{title}\n{}", indented(&lines)))
        .collect();
    shown.join("\n\n")
}

fn indented(lines: &[String]) -> String {
    let lines = if lines.is_empty() {
        &["none".to_owned()][..]
    } else {
        lines
    };
    let shown: Vec<String> = lines.iter().map(|line| format!("  {line}")).collect();
    shown.join("\n")
}

/// `label  value` lines, the values lined up.
fn pairs(rows: Vec<(&str, String)>) -> Vec<String> {
    let width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
    rows.into_iter()
        .map(|(label, value)| format!("{label:<width$}  {value}"))
        .collect()
}

fn overview(job: &JobView, context: &Context) -> Vec<String> {
    let mut rows = vec![
        ("ID", context.id.clone()),
        ("Name", job.name.clone()),
        ("State", StateName::of(job.state).text()),
        ("Progress", progress(job)),
        ("Queue", context.queue.clone()),
        ("Category", job.category.clone()),
    ];
    if let Some(directory) = &job.directory {
        rows.push(("Folder", directory.clone()));
    }
    rows.push(("Added", utc(job.created_at)));
    if let Some(at) = job.completed_at {
        rows.push(("Completed", utc(at)));
    }
    if let Some(error) = &job.error {
        let reason = error
            .message
            .as_deref()
            .map_or(String::new(), |text| format!(": {text}"));
        rows.push(("Error", format!("{}{reason}", error.kind)));
    }
    pairs(rows)
}

fn progress(job: &JobView) -> String {
    let done = iec(job.completed_bytes);
    match job.total_bytes {
        Some(total) if total > 0 => {
            let percent = u128::from(job.completed_bytes.min(total)) * 100 / u128::from(total);
            format!("{percent}%  {done} of {}", iec(total))
        }
        _ => format!("{done} of an unknown size"),
    }
}

fn connections(job: &JobView) -> Vec<String> {
    let views = job.connections.iter().flatten();
    let lines = views.map(|connection| {
        let status = serde_json::to_value(connection.status).expect("a unit enum is plain JSON");
        let host = connection.host.as_deref().unwrap_or("-");
        let speed = iec(connection.bytes_per_second);
        format!("{}  {host}  {speed}/s", status.as_str().unwrap_or("-"))
    });
    lines.collect()
}

fn checksums(job: &JobView) -> Vec<String> {
    let lines = job.checksums.iter().map(|checksum| {
        let status = serde_json::to_value(checksum.status).expect("a unit enum is plain JSON");
        let expected = &checksum.expected;
        format!(
            "{}  {}  {expected}",
            checksum.algorithm,
            status.as_str().unwrap_or("-")
        )
    });
    lines.collect()
}

fn request(job: &JobView) -> Vec<String> {
    let Some(request) = &job.request else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if let Some(agent) = &request.user_agent {
        rows.push(("User agent", agent.clone()));
    }
    if let Some(origin) = &request.referrer_origin {
        rows.push(("Referrer", origin.clone()));
    }
    if !request.header_names.is_empty() {
        rows.push((
            "Headers",
            format!("{} (values hidden)", request.header_names.join(", ")),
        ));
    }
    if let Some(cookies) = &request.cookies {
        rows.push(("Cookies", format!("{} (values hidden)", cookies.names.join(", "))));
    }
    if let Some(credentials) = &request.credentials {
        let scheme = serde_json::to_value(credentials.scheme).expect("a unit enum is plain JSON");
        rows.push(("Sign-in", format!("{} (hidden)", scheme.as_str().unwrap_or("-"))));
    }
    pairs(rows)
}
