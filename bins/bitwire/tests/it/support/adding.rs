//! What the fake engine answers `job.add` with: a new download for each
//! row, unless a held job has its link, which `onDuplicate` then decides;
//! a row whose key a download it made holds is that download, the same
//! add; a link that is not `https` is refused at its row, adding none, by
//! its rule when it names a file on a share; and a magnet link or
//! `.torrent` file is refused with the other torrent inputs of the call, as
//! the engine's gate does. A result lists the first views by the engine's
//! listing rule and every id.

use bw_core::api::job::JobView;
use bw_core::api::listing::Listing;
use bw_core::api::{ErrorData, ErrorKind, RefusalDetail, RpcError};
use bw_core::job::State;
use bw_core::locator::LocatorRule;
use serde_json::{Value, json};

use super::library::{default_queue, job};

/// Where the fake saves a download that names no folder.
pub const DOWNLOADS: &str = "/srv/downloads";

/// The downloads the fake made, each with the key of the row that made it.
pub type Made = Vec<(Value, JobView)>;

const DIGITS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The id of the `n`th download the fake makes, from 0: 23 letters and
/// three digits in base 32, which tell the ids apart in order.
pub fn added_id(n: usize) -> String {
    let digit = |shift: usize| char::from(DIGITS[(n >> shift) & 31]);
    format!("01KAAAAAAAAAAAAAAAAAAAA{}{}{}", digit(10), digit(5), digit(0))
}

/// `job.add`; the downloads it makes join `made` only when it adds.
pub fn add(params: &Value, jobs: &[JobView], made: &mut Made) -> Result<Value, RpcError> {
    let rows = params["inputs"].as_array().cloned().unwrap_or_default();
    if let Some(at) = rows.iter().position(|row| link(row).starts_with(r"\\")) {
        return Err(network_path(at, link(&rows[at])));
    }
    let torrents: Vec<usize> = (0..rows.len())
        .filter(|at| is_torrent(link(&rows[*at])))
        .collect();
    if !torrents.is_empty() {
        return Err(gate(&torrents));
    }
    if let Some(at) = rows.iter().position(|row| !link(row).starts_with("https://")) {
        return Err(unsupported(at));
    }
    let policy = params["onDuplicate"].as_str().unwrap_or("error");
    let mut answer = Answer::default();
    for (index, row) in rows.iter().enumerate() {
        if let Some((_, view)) = made.iter().find(|(key, _)| *key == row["key"]) {
            answer.same.push(json!({ "index": index, "id": view.id }));
            continue;
        }
        let held = jobs.iter().find(|job| job.input == link(row));
        match (held, policy) {
            (Some(held), "skip") => answer.skipped.push(held.clone()),
            (Some(held), "error") => return Err(duplicate(&held.id)),
            _ => {
                let n = made.len() + answer.added.len();
                answer
                    .added
                    .push((row["key"].clone(), view_of(n, row, &params["options"])));
            }
        }
    }
    Ok(answer.into_value(made))
}

#[derive(Default)]
struct Answer {
    added: Made,
    skipped: Vec<JobView>,
    same: Vec<Value>,
}

impl Answer {
    fn into_value(self, made: &mut Made) -> Value {
        let views: Vec<&JobView> = self.added.iter().map(|(_, view)| view).collect();
        let listing = Listing::default();
        let mut value = json!({
            "jobs": listing.first(&views).expect("views"),
            "addedCount": views.len(),
            "ids": views.iter().map(|job| job.id.clone()).collect::<Vec<_>>(),
            "skippedCount": self.skipped.len(),
        });
        if !self.skipped.is_empty() {
            value["skipped"] = json!(listing.first(&self.skipped).expect("views"));
        }
        if !self.same.is_empty() {
            value["sameAdd"] = json!(self.same);
        }
        made.extend(self.added);
        value
    }
}

fn link(row: &Value) -> &str {
    row["input"].as_str().unwrap_or_default()
}

fn view_of(n: usize, row: &Value, options: &Value) -> JobView {
    let name = link(row).rsplit('/').next().unwrap_or_default();
    let mut view = job(&added_id(n), name, State::Queued);
    view.input = link(row).to_owned();
    view.directory = Some(options["directory"].as_str().unwrap_or(DOWNLOADS).to_owned());
    view.queue = options["queue"]
        .as_str()
        .map_or_else(default_queue, str::to_owned);
    view
}

fn is_torrent(link: &str) -> bool {
    link.starts_with("magnet:") || link.ends_with(".torrent")
}

fn gate(torrents: &[usize]) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::InvalidInput);
    data.detail = Some(RefusalDetail::TorrentsUnavailable);
    data.inputs = Some(torrents.iter().map(|at| *at as u64).collect());
    RpcError::with_data(data, "torrents are not available in this build")
}

fn unsupported(at: usize) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::UnsupportedLocator);
    data.path = Some(format!("inputs[{at}].input"));
    RpcError::with_data(data, "no protocol takes this link")
}

/// The engine's refusal of a file on a share, by its rule (#464).
fn network_path(at: usize, link: &str) -> RpcError {
    let mut data = ErrorData::of(ErrorKind::UnsupportedLocator);
    data.path = Some(format!("inputs[{at}].input"));
    data.rule = Some(LocatorRule::NetworkPath.into());
    RpcError::with_data(data, format!("{link} isn't on one of this computer's own drives"))
}

fn duplicate(id: &str) -> RpcError {
    RpcError::new(ErrorKind::Duplicate, format!("already a job: {id}"))
}
