//! A state store over [`MemoryState`] that can hold one read of a job, of
//! the queues, of the jobs with some inputs, or of a setting, after it read the records, so a test can land a change
//! between a read and what the reader does with it, can refuse the
//! batches a test picks, and can fail reads of the queues; and can hold,
//! fail, or bound the reads a list view makes.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bw_core::ids::JobId;
use bw_core::ports::{StateErrorKind, StateWrite};
use bw_testkit::fakes::MemoryState;
use tokio::sync::watch;

use super::within;

mod lists;
mod port;

type Refusal = Box<dyn Fn(&StateWrite) -> bool + Send + Sync>;

pub struct GatedState {
    pub inner: Arc<MemoryState>,
    is_holding: AtomicBool,
    /// The job whose next read is held, whichever reads come first.
    holding_job: Mutex<Option<JobId>>,
    is_holding_queues: AtomicBool,
    is_holding_inputs: AtomicBool,
    /// The setting whose next read is held.
    holding_setting: Mutex<Option<String>>,
    is_holding_history: AtomicBool,
    is_holding_ageing: AtomicBool,
    /// How many jobs each batch that started jobs ageing started.
    ageing: Mutex<Vec<u64>>,
    /// Reads held now.
    held: watch::Sender<usize>,
    is_released: watch::Sender<bool>,
    refused: Mutex<Option<Refusal>>,
    refused_as: Mutex<StateErrorKind>,
    data_folder: Mutex<Option<PathBuf>>,
    /// Reads of the queues still to fail.
    failing_queues_reads: AtomicUsize,
    /// Reads of jobs and what belongs to them, each counted once.
    job_reads: AtomicUsize,
    lists: lists::Lists,
}

impl GatedState {
    pub fn new(inner: Arc<MemoryState>) -> Self {
        Self {
            inner,
            is_holding: AtomicBool::new(false),
            holding_job: Mutex::new(None),
            is_holding_queues: AtomicBool::new(false),
            is_holding_inputs: AtomicBool::new(false),
            holding_setting: Mutex::new(None),
            is_holding_history: AtomicBool::new(false),
            is_holding_ageing: AtomicBool::new(false),
            ageing: Mutex::default(),
            held: watch::Sender::new(0),
            is_released: watch::Sender::new(false),
            refused: Mutex::new(None),
            refused_as: Mutex::new(StateErrorKind::Io),
            data_folder: Mutex::new(None),
            failing_queues_reads: AtomicUsize::new(0),
            job_reads: AtomicUsize::new(0),
            lists: lists::Lists::default(),
        }
    }

    /// The next read of a job reads the record, then waits for
    /// [`Self::release`] before it hands it over.
    pub fn hold_next_job_read(&self) {
        self.is_released.send_replace(false);
        self.is_holding.store(true, Ordering::SeqCst);
    }

    /// The next read of `job` reads the record, then waits for
    /// [`Self::release`] before it hands it over.
    pub fn hold_next_read_of(&self, job: JobId) {
        self.is_released.send_replace(false);
        self.holding_job.lock().expect("held job").replace(job);
    }

    /// The next read of the queues reads them, then waits for
    /// [`Self::release`] before it hands them over.
    pub fn hold_next_queues_read(&self) {
        self.is_released.send_replace(false);
        self.is_holding_queues.store(true, Ordering::SeqCst);
    }

    /// The next read of the jobs with some inputs, which only an add's
    /// check of duplicates makes, reads them, then waits for
    /// [`Self::release`] before it hands them over.
    pub fn hold_next_inputs_read(&self) {
        self.is_released.send_replace(false);
        self.is_holding_inputs.store(true, Ordering::SeqCst);
    }

    /// The next read of the setting `key` reads it, then waits for
    /// [`Self::release`] before it hands it over.
    pub fn hold_next_read_of_setting(&self, key: &str) {
        self.is_released.send_replace(false);
        self.holding_setting
            .lock()
            .expect("held setting")
            .replace(key.to_owned());
    }

    /// How many reads of jobs, their resources, and their belongings
    /// were made so far.
    pub fn job_reads(&self) -> usize {
        self.job_reads.load(Ordering::SeqCst)
    }

    fn count_read(&self) {
        self.job_reads.fetch_add(1, Ordering::SeqCst);
    }

    /// The next read of the jobs past a policy reads them, then waits for
    /// [`Self::release`] before it hands them over; a read of the jobs not
    /// yet ageing goes by.
    pub fn hold_next_history_read(&self) {
        self.is_released.send_replace(false);
        self.is_holding_history.store(true, Ordering::SeqCst);
    }

    /// The next batch that starts jobs ageing does so, then waits for
    /// [`Self::release`] before it says how many.
    pub fn hold_next_ageing(&self) {
        self.is_released.send_replace(false);
        self.is_holding_ageing.store(true, Ordering::SeqCst);
    }

    /// How many jobs each batch that started jobs ageing started, in order.
    pub fn ageing_batches(&self) -> Vec<u64> {
        self.ageing.lock().expect("ageing").clone()
    }

    /// Once a read waits at the hold, within paused time's patience.
    pub async fn read_held(&self) {
        let mut held = self.held.subscribe();
        let reached = within(held.wait_for(|count| *count > 0)).await;
        assert!(reached.is_some(), "no read was ever held");
    }

    pub fn release(&self) {
        self.is_released.send_replace(true);
    }

    /// Refuses, as a failing disk, every batch with a write `is_refused`
    /// picks.
    pub fn refuse_batches_with(&self, is_refused: impl Fn(&StateWrite) -> bool + Send + Sync + 'static) {
        self.refused
            .lock()
            .expect("refusal")
            .replace(Box::new(is_refused));
    }

    /// Refuses, as a full disk, every batch with a write `is_refused` picks.
    pub fn fill_with(&self, is_refused: impl Fn(&StateWrite) -> bool + Send + Sync + 'static) {
        *self.refused_as.lock().expect("refusal kind") = StateErrorKind::NoSpace;
        self.refuse_batches_with(is_refused);
    }

    /// Stores every batch again.
    pub fn accept_batches(&self) {
        self.refused.lock().expect("refusal").take();
    }

    pub fn kept_in(&self, folder: PathBuf) {
        self.data_folder.lock().expect("data folder").replace(folder);
    }

    fn refusal_kind(&self) -> StateErrorKind {
        *self.refused_as.lock().expect("refusal kind")
    }

    /// The next `count` reads of the queues fail, as a failing disk.
    pub fn fail_next_queues_reads(&self, count: usize) {
        self.failing_queues_reads.store(count, Ordering::SeqCst);
    }

    fn is_failing_queues_read(&self) -> bool {
        let take_one = |left: usize| left.checked_sub(1);
        let failing = &self.failing_queues_reads;
        failing
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, take_one)
            .is_ok()
    }

    async fn wait_if_held(&self, is_holding: &AtomicBool) {
        if !is_holding.swap(false, Ordering::SeqCst) {
            return;
        }
        self.held.send_modify(|count| *count += 1);
        let mut released = self.is_released.subscribe();
        released
            .wait_for(|is_released| *is_released)
            .await
            .expect("the store outlives its reads");
        self.held.send_modify(|count| *count -= 1);
    }

    fn is_refused(&self, writes: &[StateWrite]) -> bool {
        let refused = self.refused.lock().expect("refusal");
        refused
            .as_ref()
            .is_some_and(|is_refused| writes.iter().any(is_refused))
    }
}
