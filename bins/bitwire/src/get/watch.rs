//! The watch: the download followed until it is over, its progress drawn
//! as it goes, and its verdict ended on the job's own status.

use std::time::Duration;

use bw_core::api::events::{JobStateEvent, ProgressEvent};
use bw_core::api::job::JobView;
use bw_rpc_client::Event;
use serde::Serialize;
use serde_json::json;

use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::output::Output;

use super::Interrupt;
use super::cancelled;
use super::is_over;
use super::line;
use super::report::Place;
use super::view_of;

/// A plain line comes out this often off a terminal, and an engine with no
/// events is asked for the job's view this often.
const TICK: Duration = Duration::from_secs(5);

/// What the watch woke on.
enum Heard {
    Event(Box<Event>),
    Tick,
    Cancelled,
}

pub(super) struct Watch<'a> {
    pub(super) session: &'a mut crate::connect::Session,
    pub(super) id: String,
    /// None when the engine has no events to subscribe to.
    pub(super) subscription: Option<u64>,
    pub(super) output: Output,
    pub(super) place: Place<'a>,
    pub(super) keep_partial: bool,
    pub(super) view: JobView,
    /// The rate the last progress event of this job reported.
    pub(super) rate: u64,
    /// True once a progress line is drawn, so the verdict clears it.
    pub(super) drawn: bool,
}

impl Watch<'_> {
    pub(super) async fn looped(
        &mut self,
        mut interrupt: Interrupt,
        console: &mut Console<'_>,
    ) -> Result<Printed, Failure> {
        loop {
            let heard = tokio::select! {
                event = self.session.next_event(), if self.subscription.is_some() => Heard::Event(Box::new(event?)),
                _ = tokio::time::sleep(TICK) => Heard::Tick,
                _ = interrupt.received.recv() => Heard::Cancelled,
            };
            match heard {
                Heard::Cancelled => return self.cancelled(console).await,
                Heard::Tick => {
                    self.view = view_of(self.session, &self.id).await?;
                    if is_over(self.view.state) {
                        return self.ended(console).await;
                    }
                    self.show(console)?;
                }
                Heard::Event(event) => match *event {
                    Event::JobProgress(progress) => {
                        self.stream_progress(&progress, console)?;
                        self.heard(&progress);
                        self.redraw(console)?;
                    }
                    Event::JobState(state) if state.id == self.id => {
                        self.stream(&*state, console)?;
                        if is_over(state.current) {
                            return self.finished(&state, console).await;
                        }
                        self.view.state = state.current;
                    }
                    Event::Resync(_) => {
                        self.view = view_of(self.session, &self.id).await?;
                        if is_over(self.view.state) {
                            return self.ended(console).await;
                        }
                    }
                    _ => {}
                },
            }
        }
    }

    /// The watch ended on a view: the job is over as the engine last said.
    pub(super) async fn ended(&mut self, console: &mut Console<'_>) -> Result<Printed, Failure> {
        self.leave(console).await;
        self.stream(&self.view, console)?;
        let printed = self
            .place
            .verdict(self.view.state, &self.view, self.view.error.as_ref());
        Ok(self.concluded(printed))
    }

    /// The line redrawn in place, on a terminal only.
    pub(super) fn redraw(&mut self, console: &mut Console<'_>) -> Result<(), Failure> {
        if !self.is_drawing(console) {
            return Ok(());
        }
        self.drawn = true;
        let text = format!("\r{}\x1b[K", line::of(&self.view, self.rate));
        console
            .progress(&text)
            .map_err(|error| Failure::unwritten(&error))
    }

    /// What a progress event of this job says about its sizes and rate.
    fn heard(&mut self, progress: &ProgressEvent) {
        for job in progress.jobs.iter().filter(|job| job.id == self.id) {
            self.view.completed_bytes = job.completed_bytes;
            if job.total_bytes.is_some() {
                self.view.total_bytes = job.total_bytes;
            }
            self.rate = job.bytes_per_second;
        }
    }

    /// A plain line off a terminal, the line redrawn on one.
    fn show(&mut self, console: &mut Console<'_>) -> Result<(), Failure> {
        if !self.says() {
            return Ok(());
        }
        self.drawn = true;
        let line = line::of(&self.view, self.rate);
        let text = if console.terminal().width.is_some() {
            format!("\r{line}\x1b[K")
        } else {
            format!("{line}\n")
        };
        console
            .progress(&text)
            .map_err(|error| Failure::unwritten(&error))
    }

    fn clear(&mut self, console: &mut Console<'_>) {
        if !self.drawn || !self.is_drawing(console) {
            return;
        }
        self.drawn = false;
        let _ = console.progress("\r\x1b[K");
    }

    /// True when this command may say anything at all.
    fn says(&self) -> bool {
        !self.output.is_json && !self.output.is_quiet
    }

    /// True when a progress line is drawn in place.
    fn is_drawing(&self, console: &Console<'_>) -> bool {
        self.says() && console.terminal().width.is_some()
    }

    /// Clears the drawn line and lets the subscription go; an engine that
    /// refuses the unsubscribe is left to close it with the connection.
    async fn leave(&mut self, console: &mut Console<'_>) {
        self.clear(console);
        if let Some(subscription) = self.subscription.take() {
            let _ = self.session.unsubscribe(subscription).await;
        }
    }

    /// The watch ended on a state event: its own state and error are the
    /// verdict's, and its view the job as the engine sent it, read again
    /// when it left none.
    async fn finished(
        &mut self,
        state: &JobStateEvent,
        console: &mut Console<'_>,
    ) -> Result<Printed, Failure> {
        let error = state.error.as_ref();
        let view = match state.job.clone() {
            Some(job) => job,
            None => view_of(self.session, &self.id).await?,
        };
        self.leave(console).await;
        self.stream(&view, console)?;
        let printed = self.place.verdict(state.current, &view, error);
        Ok(self.concluded(printed))
    }

    /// The verdict as the command ends: `--json` has streamed its document
    /// already, so no human line follows it.
    fn concluded(&self, printed: Printed) -> Printed {
        if self.output.is_json {
            Printed {
                out: String::new(),
                ..printed
            }
        } else {
            printed
        }
    }

    /// Ctrl-C: the download is cancelled and its partial file deleted,
    /// unless `--keep-partial` says to keep it.
    async fn cancelled(&mut self, console: &mut Console<'_>) -> Result<Printed, Failure> {
        self.leave(console).await;
        let mut params = json!({ "ids": [self.id] });
        if self.keep_partial {
            params["deleteData"] = json!(false);
        }
        self.session.call("job.remove", params).await?;
        Ok(cancelled(self.output.is_json))
    }

    /// `--json`: one line per event, as the engine sent it.
    fn stream<T: Serialize>(&self, event: &T, console: &mut Console<'_>) -> Result<(), Failure> {
        if !self.output.is_json || self.output.is_quiet {
            return Ok(());
        }
        let line =
            serde_json::to_value(event).map_err(|error| Failure::new(exit::FAILURE, error.to_string()))?;
        console
            .result(&line.to_string())
            .map_err(|error| Failure::unwritten(&error))
    }

    /// A progress event of every job but this one is left out.
    fn stream_progress(&self, progress: &ProgressEvent, console: &mut Console<'_>) -> Result<(), Failure> {
        let jobs: Vec<_> = progress.jobs.iter().filter(|job| job.id == self.id).collect();
        if jobs.is_empty() {
            return Ok(());
        }
        let ours = ProgressEvent {
            seq: progress.seq,
            jobs: jobs.into_iter().cloned().collect(),
        };
        self.stream(&ours, console)
    }
}
