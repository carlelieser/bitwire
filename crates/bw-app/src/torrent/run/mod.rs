//! One attempt at a torrent job: lay its files out, open their parts,
//! join the swarm, record pieces as they verify, and place the files once
//! every selected piece is on disk (ARCHITECTURE §6.3).

mod finish;
mod parts;
mod session;
mod tally;

use std::path::PathBuf;
use std::sync::Arc;

use bw_core::job::JobErrorKind;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{AdapterFailure, JobRecord, Retry, StateWrite, SwarmPort};
use bw_core::torrent::{FilePriority, Metainfo, Selection, TorrentRecord};

use super::add::fresh_progress;
use crate::actor::Halt;
use crate::halt::{app_failure, file_exists, invalid_target, state_failure, storage_halt};
use crate::torrent::announce::{AnnounceSources, parse_stored};
use crate::transfer::Attempt;
use parts::{Opening, Parts, PrepareError};
pub(crate) use parts::{TorrentData, data_of};
use session::Joining;
use tally::Tally;

/// What one attempt works on.
pub(super) struct Job {
    pub record: JobRecord,
    pub torrent: TorrentRecord,
    pub folder: PathBuf,
}

impl Attempt<'_> {
    /// Runs the attempt of a torrent job over `swarm`.
    pub(crate) async fn run_torrent(&mut self, record: JobRecord, swarm: &dyn SwarmPort) -> Result<(), Halt> {
        let state = &self.shared.jobs.state;
        let torrent = state.torrent(self.id).await.map_err(state_failure)?;
        let progress = state.torrent_progress(self.id).await.map_err(state_failure)?;
        let torrent = torrent.ok_or_else(|| fatal("the job has no torrent"))?;
        let Some(stored) = torrent.metainfo.clone() else {
            return Err(fatal("the torrent's metadata is not known yet"));
        };
        let (metainfo, sources) = parse_stored(&stored).map_err(|error| fatal(&error.to_string()))?;
        let sources = AnnounceSources::of(&torrent, Some((&metainfo, &sources)), &metainfo.info_hashes());
        let metainfo = Arc::new(metainfo);
        let progress = progress.unwrap_or_else(|| fresh_progress(&metainfo));
        let folder = self.folder_of(&record);
        let mut job = Job {
            record,
            torrent,
            folder,
        };
        self.lay_out(&mut job, &metainfo).await?;
        let priorities = priorities_of(&job.torrent, &metainfo);
        let mut tally = Tally::new(metainfo, progress, priorities);
        self.check_skip(&job, &tally).await?;
        self.check_room(&job, &tally).await?;
        let mut parts = self.open_parts(&job, &tally).await?;
        match self
            .swarm_run(Joining { swarm, sources }, &mut tally, &parts)
            .await
        {
            Ok(()) => self.finish_torrent(&mut job, &mut tally, parts).await,
            Err(halt) => Err(self.release_torrent(halt, &mut tally, &mut parts).await),
        }
    }

    fn folder_of(&self, record: &JobRecord) -> PathBuf {
        let settings = self.shared.settings.get();
        record
            .directory
            .clone()
            .unwrap_or_else(|| settings.default_dir.clone())
    }

    /// Places the files below the job's folder once, keeping where they
    /// went, so a later change to how names are cleaned never moves them.
    async fn lay_out(&self, job: &mut Job, torrent: &Metainfo) -> Result<(), Halt> {
        if !job.torrent.placed.is_empty() {
            return Ok(());
        }
        job.torrent.placed = parts::placements(torrent, &job.record.name);
        let write = StateWrite::PutTorrent {
            job: self.id,
            torrent: Box::new(job.torrent.clone()),
        };
        self.shared.jobs.commit(vec![write]).await.map_err(app_failure)
    }

    /// Under **Skip**, fails before fetching when the job's root or any
    /// selected file already exists, so no byte is fetched for a file
    /// the job would keep.
    async fn check_skip(&self, job: &Job, tally: &Tally) -> Result<(), Halt> {
        if job.record.conflict.policy != ConflictPolicy::Skip {
            return Ok(());
        }
        let storage = self.shared.storage.as_ref();
        let root = parts::target(&job.folder, &job.record.name).map_err(invalid_target)?;
        let mut targets = vec![root];
        for index in tally.selected_files() {
            targets
                .push(parts::placed_target(&job.folder, &job.torrent.placed, index).map_err(invalid_target)?);
        }
        for target in targets {
            if storage.exists(&target).await.map_err(storage_halt)? {
                return Err(file_exists(ConflictPolicy::Skip));
            }
        }
        Ok(())
    }

    /// Refuses to start when the volume cannot hold the selected bytes not
    /// on disk yet; nothing else, such as a magnet link's `xl`, counts.
    async fn check_room(&self, job: &Job, tally: &Tally) -> Result<(), Halt> {
        let needed = tally.selected_bytes().saturating_sub(tally.completed_bytes());
        let space = crate::space::nearest(self.shared.storage.as_ref(), &job.folder).await;
        match space {
            Ok(space) if space.available_bytes < needed => Err(Halt::DiskFull),
            // A volume that cannot be measured is found full by its writes.
            _ => Ok(()),
        }
    }

    async fn open_parts(&self, job: &Job, tally: &Tally) -> Result<Parts, Halt> {
        let storage = self.shared.storage.as_ref();
        let store = parts::store_target(&job.folder, &job.record).map_err(invalid_target)?;
        let opening = Opening {
            torrent: &tally.torrent,
            placed: &job.torrent.placed,
            priorities: &tally.priorities,
            folder: &job.folder,
            store,
        };
        let preallocate = self.shared.settings.get().preallocate;
        match parts::prepare(storage, opening, preallocate).await {
            Ok(parts) => Ok(parts),
            Err((mut opened, error)) => {
                let halt = match error {
                    PrepareError::Target(error) => invalid_target(error),
                    PrepareError::Storage(error) => storage_halt(error),
                };
                // The open parts keep their bytes; the halt says why.
                drop(opened.close(storage).await);
                Err(halt)
            }
        }
    }

    /// Records what was flushed and lets go of the parts, which a removal
    /// deletes once the job is off the list.
    async fn release_torrent(&self, halt: Halt, tally: &mut Tally, parts: &mut Parts) -> Halt {
        let storage = self.shared.storage.as_ref();
        let saved = self.checkpoint_torrent(tally, parts).await;
        let closed = parts.close(storage).await.map_err(storage_halt);
        match saved.and(closed).err().unwrap_or(halt) {
            Halt::Failure { failure, .. } => Halt::Failure {
                failure,
                has_progressed: tally.has_progressed(),
            },
            other => other,
        }
    }
}

/// The job's file priorities as stored with its torrent; every file at
/// normal for a torrent stored before it had any.
fn priorities_of(torrent: &TorrentRecord, metainfo: &Metainfo) -> Vec<FilePriority> {
    if torrent.priorities.is_empty() {
        return Selection::all(metainfo).priorities().to_vec();
    }
    torrent.priorities.clone()
}

/// A failure no retry mends.
fn fatal(message: &str) -> Halt {
    Halt::from(AdapterFailure::new(JobErrorKind::NoSource, Retry::Fatal, message))
}

/// The swarm ended before every selected piece verified.
fn unfinished(tally: &Tally) -> Halt {
    let message = format!(
        "got {} of {} bytes from the swarm",
        tally.completed_bytes(),
        tally.selected_bytes()
    );
    Halt::from(AdapterFailure::new(
        JobErrorKind::Network,
        Retry::Transient,
        message,
    ))
}
