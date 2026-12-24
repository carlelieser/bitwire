//! Leaving: the trackers that know of the session are told it stopped,
//! and that it completed if it has not said so yet, within a deadline.

use bw_core::torrent::announce::AnnounceEvent;

use super::flight::{self, Flight, Target};
use super::tiers::Seat;
use super::{Announcer, Figures};

impl Announcer {
    /// Tells each tracker that answered since the session joined that it
    /// completed, if it did and has not said so yet, and that it stopped;
    /// within a short deadline on the clock, so a dead tracker never holds
    /// a pause, a removal, or the engine's stop.
    pub async fn leave(mut self, figures: &Figures) {
        self.flight = None;
        self.announcing.forget(self.job);
        let Some(port) = figures.port.filter(|port| *port != 0) else {
            return;
        };
        let flights = self.farewells(Figures {
            port: Some(port),
            ..*figures
        });
        let farewells = async {
            for flight in flights {
                drop(flight.into_reply().await);
            }
        };
        tokio::select! {
            biased;
            () = farewells => {}
            () = self.clock.sleep(flight::LEAVE_DEADLINE) => {}
        }
    }

    /// `completed`, if not said yet, then `stopped`, to each tracker that
    /// answered since the session joined.
    fn farewells(&self, figures: Figures) -> Vec<Flight> {
        let mut events = Vec::new();
        if self.event == AnnounceEvent::Completed {
            events.push(AnnounceEvent::Completed);
        }
        events.push(AnnounceEvent::Stopped);
        let mut flights = Vec::new();
        for (hash, url) in &self.started {
            for event in &events {
                let target = Target {
                    seat: Seat { tier: 0, index: 0 },
                    hash: *hash,
                    url: url.clone(),
                };
                let announce = self.announce(&target, *event, figures);
                flights.push(self.send(target, announce));
            }
        }
        flights
    }
}
