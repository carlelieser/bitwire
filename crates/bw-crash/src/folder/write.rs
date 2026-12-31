//! Every name is reached through the folder's checked handle, so a link
//! planted at one is never followed, replaced or removed.

use std::fs::File;
use std::io::{self, Write};

use bw_private::CheckedFolder;

use super::lock::{self, RunLock};
use super::run::{Held, Kept};
use super::saved::{PARTIAL, Saved};
use super::{KEPT, NAMES_TRIED};
use crate::Report;

pub(super) fn keep(held: &mut Held, next: &mut u64, kept: &Kept) -> io::Result<()> {
    if !kept.report.fatal && (held.count_if_capped() || held.wrote_at(kept.at)) {
        return Ok(());
    }
    let saved = write_new(&held.crashes, next, kept)?;
    held.add(saved, kept.report.fatal);
    remove_oldest(&held.crashes, Some(held))
}

/// A taken name is passed over, never replaced. Two processes with one id,
/// as two containers on one data volume can have, can still race; the
/// rename that ends the write then replaces the other's file.
fn write_new(crashes: &CheckedFolder, next: &mut u64, kept: &Kept) -> io::Result<Saved> {
    let text = serde_json::to_vec_pretty(&kept.report).map_err(io::Error::other)?;
    let mut refused = io::Error::new(io::ErrorKind::AlreadyExists, "every name tried is taken");
    for _ in 0..NAMES_TRIED {
        let saved = Saved::new(kept.at, std::process::id(), *next);
        *next += 1;
        // A name the system cannot tell is free is taken.
        if crashes.exists(saved.name()).unwrap_or(true) {
            continue;
        }
        let partial = format!("{}{PARTIAL}", saved.name());
        let written = crashes.create_new(&partial).and_then(|file| {
            write_whole(file, &text)
                .and_then(|()| crashes.rename(&partial, saved.name()))
                .inspect_err(|_| drop(crashes.remove_file(&partial)))
        });
        match written {
            Ok(()) => return Ok(saved),
            Err(error) => refused = error,
        }
    }
    Err(refused)
}

/// Never removes a running process's reports: this run's, whatever the
/// clock said when they were written, and those of runs whose lock another
/// process holds.
pub(super) fn remove_oldest(crashes: &CheckedFolder, ours: Option<&Held>) -> io::Result<()> {
    let names = crashes.names()?;
    let own_lock = ours.map_or("", |held| held.lock.name());
    let running = lock::running(crashes, &names, own_lock);
    let mut every: Vec<Saved> = names.iter().filter_map(|name| Saved::of_file(name)).collect();
    every.sort_by(Saved::is_listed_before);
    let mut removed = Ok(());
    for old in every.iter().skip(KEPT) {
        let is_ours = ours.is_some_and(|held| held.wrote(old.name()));
        if !is_ours && !running.iter().any(|lock| lock.covers(old)) {
            removed = removed.and(gone(crashes.remove_file(old.name())));
        }
    }
    removed
}

/// A removal that found nothing to remove: another writer was first.
fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

fn write_whole(mut file: File, text: &[u8]) -> io::Result<()> {
    file.write_all(text)?;
    file.sync_all()
}

/// A run whose lock is left unheld ended without a clean exit, so its last
/// report is marked fatal even when it was written as not known to be.
/// Best effort: a failure leaves the report as it was.
pub(super) fn mark_unclean_runs(crashes: &CheckedFolder, ours: &str) {
    let Ok(names) = crashes.names() else {
        return;
    };
    for stale in lock::unheld(crashes, &names, ours) {
        mark_last_of(crashes, &names, &stale);
    }
}

fn mark_last_of(crashes: &CheckedFolder, names: &[String], stale: &RunLock) {
    let Some(last) = names
        .iter()
        .filter_map(|name| Saved::named(name))
        .filter(|saved| stale.covers(saved))
        .max_by_key(|saved| (saved.time, saved.counter))
    else {
        return;
    };
    let Ok(bytes) = crashes.read(last.name()) else {
        return;
    };
    let Ok(mut report) = serde_json::from_slice::<Report>(&bytes) else {
        return;
    };
    if report.fatal {
        return;
    }
    report.fatal = true;
    let Ok(text) = serde_json::to_vec_pretty(&report) else {
        return;
    };
    let mut attempt = 0;
    while attempt < NAMES_TRIED {
        let temporary = format!("{}.mark-{attempt}", last.name());
        let written = crashes
            .create_new(&temporary)
            .and_then(|file| write_whole(file, &text))
            .inspect_err(|_| drop(crashes.remove_file(&temporary)));
        if written.is_err() {
            attempt += 1;
            continue;
        }
        // A report pruned meanwhile is not put back.
        if crashes.exists(last.name()).unwrap_or(false) {
            drop(crashes.rename(&temporary, last.name()));
        } else {
            drop(crashes.remove_file(&temporary));
        }
        return;
    }
}
