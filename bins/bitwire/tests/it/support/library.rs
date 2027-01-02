//! Keeps what it was asked, so a test sees what the command sent.

use std::path::Path;
use std::sync::{Arc, Mutex};

use bw_core::api::job::JobView;
use bw_core::api::{Request, Response, RpcError};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::JobRecord;
use serde_json::{Value, json};

use super::adding::{self, Made};
use super::answers::{engine_status, get, list, queues};
use super::changes;
use super::duplicates;
use super::fake::{serve_dropping_reply, serve_pushing, welcome};

pub fn default_queue() -> String {
    QueueId::from_parts(1, 1).to_string()
}

pub fn night_queue() -> String {
    QueueId::from_parts(1, 2).to_string()
}

pub fn job(id: &str, name: &str, state: State) -> JobView {
    let input = Locator::parse(&format!("https://example.com/{name}")).expect("a URL");
    let mut record = JobRecord::queued(
        id.parse::<JobId>().expect("a job id"),
        QueueId::from_parts(1, 1),
        input,
    );
    record.source.name = name.to_owned();
    record.status.state = state;
    JobView::new(&record, |_| true)
}

pub fn sized(mut job: JobView, done: u64, total: Option<u64>) -> JobView {
    job.completed_bytes = done;
    job.total_bytes = total;
    job
}

#[derive(Clone, Default)]
pub struct Seen(Arc<Mutex<Vec<Request>>>);

impl Seen {
    pub fn params_of(&self, method: &str) -> Vec<Value> {
        let seen = self.0.lock().expect("seen");
        seen.iter()
            .filter(|request| request.method == method)
            .map(|request| request.params.clone())
            .collect()
    }
}

/// `None` leaves the call to the library.
pub type Override = Arc<dyn Fn(&Request) -> Option<Result<Value, RpcError>> + Send + Sync>;

pub struct Library {
    pub jobs: Vec<JobView>,
    pub page: usize,
    pub first: Override,
    pub drops: Option<&'static str>,
    /// The notifications pushed when `events.subscribe` is answered.
    pub events: Vec<Request>,
}

struct Holding {
    jobs: Vec<JobView>,
    made: Made,
}

impl Holding {
    fn all(&self) -> Vec<JobView> {
        let mut all = self.jobs.clone();
        all.extend(self.made.iter().map(|(_, view)| view.clone()));
        all.sort_by(|left, right| left.id.cmp(&right.id));
        all
    }
}

pub fn serve_library(data_dir: &Path, library: Library) -> Seen {
    let seen = Seen::default();
    let kept = seen.clone();
    let Library {
        mut jobs,
        page,
        first,
        drops,
        events,
    } = library;
    jobs.sort_by(|left, right| left.id.cmp(&right.id));
    let held = Mutex::new(Holding {
        jobs,
        made: Vec::new(),
    });
    let answer = Arc::new(move |request: &Request, _: &Path| {
        if request.method == "api.hello" {
            return Some(welcome(request));
        }
        kept.0.lock().expect("seen").push(request.clone());
        let mut held = held.lock().expect("held");
        let result = first(request).unwrap_or_else(|| answer(request, &mut held, page));
        Some(match result {
            Ok(value) => Response::success(request.id.clone(), value),
            Err(error) => Response::failure(request.id.clone(), error),
        })
    });
    match drops {
        Some(method) => serve_dropping_reply(data_dir, method, answer),
        None => {
            serve_pushing(data_dir, "t", answer, "events.subscribe", events);
        }
    }
    seen
}

fn answer(request: &Request, held: &mut Holding, page: usize) -> Result<Value, RpcError> {
    match request.method.as_str() {
        "job.list" => Ok(list(&request.params, &held.all(), page)),
        "job.get" => get(&request.params, &held.all()),
        "queue.list" => Ok(queues()),
        "job.add" => adding::add(&request.params, &held.jobs, &mut held.made),
        "job.checkDuplicates" => Ok(duplicates::of(&request.params, &held.jobs)),
        "engine.status" => Ok(engine_status()),
        "engine.shutdown" => Ok(json!({})),
        "events.subscribe" => Ok(json!({ "subscription": 1 })),
        "events.unsubscribe" => Ok(json!({})),
        "job.pause" | "job.resume" | "job.retry" | "job.move" => {
            Ok(changes::change(&request.method, &request.params, &held.jobs))
        }
        "job.remove" => Ok(changes::remove(&request.params, &held.jobs)),
        other => changes::other(other, &request.params),
    }
}

pub struct Held {
    _dir: tempfile::TempDir,
    data: std::path::PathBuf,
    pub seen: Seen,
}

impl Held {
    pub fn start(jobs: Vec<JobView>, page: usize) -> Self {
        Self::answering(jobs, page, Arc::new(|_| None))
    }

    pub fn answering(jobs: Vec<JobView>, page: usize, first: Override) -> Self {
        Self::serving(Library {
            jobs,
            page,
            first,
            drops: None,
            events: Vec::new(),
        })
    }

    /// A fake that pushes `events` when it answers `events.subscribe`, and
    /// lets `first` answer before the library.
    pub fn pushing(jobs: Vec<JobView>, page: usize, events: Vec<Request>, first: Override) -> Self {
        Self::serving(Library {
            jobs,
            page,
            first,
            drops: None,
            events,
        })
    }

    pub fn dropping_first(jobs: Vec<JobView>, method: &'static str) -> Self {
        Self::serving(Library {
            jobs,
            page: 100,
            first: Arc::new(|_| None),
            drops: Some(method),
            events: Vec::new(),
        })
    }

    pub fn dropping_first_answering(jobs: Vec<JobView>, method: &'static str, first: Override) -> Self {
        Self::serving(Library {
            jobs,
            page: 100,
            first,
            drops: Some(method),
            events: Vec::new(),
        })
    }

    fn serving(library: Library) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        let seen = serve_library(&data, library);
        Self {
            _dir: dir,
            data,
            seen,
        }
    }

    pub async fn bitwire_with_home(&self, args: &[&str], home: bitwire::Home) -> super::Ran {
        super::run_with_home(&self.args(args), home, bitwire::LocalEngine::new).await
    }

    pub async fn bitwire_without_keys(&self, args: &[&str]) -> super::Ran {
        super::run_without_keys(&self.args(args), bitwire::LocalEngine::new).await
    }

    pub async fn bitwire(&self, args: &[&str]) -> super::Ran {
        self.bitwire_on(args, bitwire::Terminal::default()).await
    }

    /// The data folder the fake serves, for a run outside this process.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data
    }

    pub async fn bitwire_asked(&self, args: &[&str], answers: &str) -> super::Ran {
        self.run(args, bitwire::Terminal::default(), Some(answers)).await
    }

    pub async fn bitwire_on(&self, args: &[&str], terminal: bitwire::Terminal) -> super::Ran {
        self.run(args, terminal, None).await
    }

    /// Asks only when `terminals` says stdin and stderr are both terminals.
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
