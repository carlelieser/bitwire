//! A fake engine that holds fixed jobs and answers `job.list` (paged by
//! cursor, as the engine pages), `job.get`, and `queue.list`, and keeps what
//! it was asked, so a test sees what the command sent.

use std::path::Path;
use std::sync::{Arc, Mutex};

use bw_core::api::job::JobView;
use bw_core::api::{ErrorKind, Request, Response, RpcError};
use bw_core::id_prefix::distinguishing_length;
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use serde_json::{Value, json};

use super::changes;
use super::fake::{serve, welcome};

pub fn default_queue() -> String {
    QueueId::from_parts(1, 1).to_string()
}

pub fn night_queue() -> String {
    QueueId::from_parts(1, 2).to_string()
}

/// A job in the default queue.
pub fn job(id: &str, name: &str, state: State) -> JobView {
    let input = Locator::parse(&format!("https://example.com/{name}")).expect("a URL");
    let mut record = JobRecord::queued(
        id.parse::<JobId>().expect("a job id"),
        QueueId::from_parts(1, 1),
        input,
    );
    record.name = name.to_owned();
    record.state = state;
    JobView::new(&record, |_| true)
}

/// `job` with `done` bytes of `total` fetched.
pub fn sized(mut job: JobView, done: u64, total: Option<u64>) -> JobView {
    job.completed_bytes = done;
    job.total_bytes = total;
    job
}

/// What the engine was asked, after the hello.
#[derive(Clone, Default)]
pub struct Seen(Arc<Mutex<Vec<Request>>>);

impl Seen {
    /// The parameters of each call of `method`, in order.
    pub fn params_of(&self, method: &str) -> Vec<Value> {
        let seen = self.0.lock().expect("seen");
        seen.iter()
            .filter(|request| request.method == method)
            .map(|request| request.params.clone())
            .collect()
    }
}

/// What a test answers a call with instead of the library; `None` leaves
/// the call to it.
pub type Override = Arc<dyn Fn(&Request) -> Option<Result<Value, RpcError>> + Send + Sync>;

/// Serves `jobs`, at most `page` to a page, in `data_dir`, answering first
/// as `first` says.
pub fn serve_library(data_dir: &Path, (jobs, page): (Vec<JobView>, usize), first: Override) -> Seen {
    let seen = Seen::default();
    let kept = seen.clone();
    let mut jobs = jobs;
    jobs.sort_by(|left, right| left.id.cmp(&right.id));
    let answer = Arc::new(move |request: &Request, _: &Path| {
        if request.method == "api.hello" {
            return Some(welcome(request));
        }
        kept.0.lock().expect("seen").push(request.clone());
        let result = first(request).unwrap_or_else(|| answer(request, &jobs, page));
        Some(match result {
            Ok(value) => Response::success(request.id.clone(), value),
            Err(error) => Response::failure(request.id.clone(), error),
        })
    });
    serve(data_dir, "t", answer);
    seen
}

fn answer(request: &Request, jobs: &[JobView], page: usize) -> Result<Value, RpcError> {
    match request.method.as_str() {
        "job.list" => Ok(list(&request.params, jobs, page)),
        "job.get" => get(&request.params, jobs),
        "queue.list" => Ok(queues()),
        "job.pause" | "job.resume" | "job.retry" | "job.move" => {
            Ok(changes::change(&request.method, &request.params, jobs))
        }
        "job.remove" => Ok(changes::remove(&request.params, jobs)),
        other => changes::other(other, &request.params),
    }
}

fn queues() -> Value {
    let queue = |id: String, name: &str, is_default: bool| json!({ "id": id, "name": name, "maxActive": 3, "isPaused": false, "isDefault": is_default });
    let mut night = queue(night_queue(), "night", false);
    night["downloadLimit"] = json!(1_048_576);
    json!({ "queues": [queue(default_queue(), "Default", true), night] })
}

fn get(params: &Value, jobs: &[JobView]) -> Result<Value, RpcError> {
    let id = params["id"].as_str().unwrap_or_default();
    let found = jobs.iter().find(|job| job.id == id);
    let found = found.ok_or_else(|| RpcError::new(ErrorKind::NotFound, "no such job"))?;
    Ok(serde_json::to_value(found).expect("a job"))
}

fn is_kept(job: &JobView, params: &Value) -> bool {
    let has = |key: &str, value: &str| {
        params
            .get(key)
            .and_then(Value::as_array)
            .is_none_or(|list| list.iter().any(|item| item == value))
    };
    let state = serde_json::to_value(job.state).expect("state");
    let is_prefixed = params["idPrefix"]
        .as_str()
        .is_none_or(|prefix| job.id.starts_with(&prefix.to_uppercase()));
    let is_queued = params["queue"].as_str().is_none_or(|queue| job.queue == queue);
    is_prefixed && is_queued && has("ids", &job.id) && has("states", state.as_str().unwrap_or_default())
}

/// A page whose cursor is how many kept jobs came before it.
fn list(params: &Value, jobs: &[JobView], page: usize) -> Value {
    let kept: Vec<&JobView> = jobs.iter().filter(|job| is_kept(job, params)).collect();
    let start: usize = params["cursor"]
        .as_str()
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let asked = params["limit"].as_u64().map_or(page, |limit| limit as usize);
    let end = (start + asked.min(page)).min(kept.len());
    let with_prefix = params["fields"] == "withPrefix";
    let rows: Vec<Value> = kept[start..end]
        .iter()
        .map(|job| {
            let mut row = serde_json::to_value(job).expect("a job");
            if with_prefix {
                row["idPrefixLength"] = json!(prefix_length(jobs, &job.id));
            }
            row
        })
        .collect();
    let mut answer = json!({ "jobs": rows });
    if end < kept.len() {
        answer["nextCursor"] = json!(end.to_string());
    }
    if params.get("cursor").is_none() {
        answer["total"] = json!(kept.len());
    }
    answer
}

fn prefix_length(jobs: &[JobView], id: &str) -> usize {
    let at = jobs.iter().position(|job| job.id == id).expect("a held job");
    let neighbour = |index: Option<usize>| index.and_then(|index| jobs.get(index)).map(|job| job.id.as_str());
    distinguishing_length(id, [neighbour(at.checked_sub(1)), neighbour(Some(at + 1))])
}

/// A running fake engine of fixed jobs, and the data folder it lives in.
pub struct Held {
    _dir: tempfile::TempDir,
    data: std::path::PathBuf,
    pub seen: Seen,
}

impl Held {
    pub fn start(jobs: Vec<JobView>, page: usize) -> Self {
        Self::answering(jobs, page, Arc::new(|_| None))
    }

    /// `start`, with the calls `first` answers answered so.
    pub fn answering(jobs: Vec<JobView>, page: usize, first: Override) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        let seen = serve_library(&data, (jobs, page), first);
        Self {
            _dir: dir,
            data,
            seen,
        }
    }

    /// Runs `bitwire` with `args` against the fake, its stdout piped.
    pub async fn bitwire(&self, args: &[&str]) -> super::Ran {
        self.bitwire_on(args, bitwire::Terminal::default()).await
    }

    /// Runs `bitwire` on a terminal where the person types `answers`.
    pub async fn bitwire_asked(&self, args: &[&str], answers: &str) -> super::Ran {
        self.run(args, bitwire::Terminal::default(), Some(answers)).await
    }

    pub async fn bitwire_on(&self, args: &[&str], terminal: bitwire::Terminal) -> super::Ran {
        self.run(args, terminal, None).await
    }

    /// Runs `bitwire` with a console that asks as the production one does:
    /// only when `terminals` says stdin and stderr are both terminals.
    pub async fn bitwire_at(
        &self,
        args: &[&str],
        terminals: bitwire::Terminals,
        answers: &str,
    ) -> super::Ran {
        super::run_asking(&self.args(args), terminals, answers, bitwire::LocalEngine::new).await
    }

    async fn run(&self, args: &[&str], terminal: bitwire::Terminal, answers: Option<&str>) -> super::Ran {
        super::run_answering(&self.args(args), (terminal, answers), bitwire::LocalEngine::new).await
    }

    fn args<'a>(&'a self, args: &[&'a str]) -> Vec<&'a str> {
        let data = self.data.to_str().expect("UTF-8");
        args.iter()
            .copied()
            .chain(["--no-spawn", "--data-dir", data])
            .collect()
    }
}
