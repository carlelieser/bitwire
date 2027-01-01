//! The start record writes these defaults out, so a default that changes must change there too.

use bw_core::ids::{JobId, QueueId};
use bw_core::locator::Locator;
use bw_core::ports::{JobConflict, JobRecord};
use bw_core::torrent::SwarmOptions;

#[test]
fn a_queued_record_holds_what_it_was_given_and_the_default_options() {
    let (id, queue) = (JobId::from_parts(7, 7), QueueId::from_parts(8, 8));
    let input = Locator::parse("https://example.com/a.iso").expect("URL");

    let queued = JobRecord::queued(id, queue, input.clone());

    assert_eq!((queued.id, queued.queue, queued.source.input), (id, queue, input));
    assert_eq!(queued.torrent.swarm, SwarmOptions::default());
    assert_eq!(queued.placement.conflict, JobConflict::default());
}
