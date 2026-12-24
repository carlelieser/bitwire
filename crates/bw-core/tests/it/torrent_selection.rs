//! File selection and seeding limits of a torrent job.

use std::time::Duration;

use bw_core::torrent::{
    FilePriority, Metainfo, Ratio, SeedLimits, SeedProgress, SeedStop, Seeding, SelectedFiles, Selection,
};
use bw_testkit::torrent::{TorrentBuilder, Version};

fn hybrid() -> Metainfo {
    let builder = TorrentBuilder::new("t", Version::Hybrid)
        .file(&["a"], vec![1; 20_000])
        .file(&["b"], vec![2; 3_000]);
    Metainfo::parse(&builder.build()).expect("parses")
}

#[test]
fn padding_is_never_selected_and_sizes_count_what_is() {
    let torrent = hybrid();
    let mut selection = Selection::all(&torrent);
    let priorities = selection.priorities().to_vec();
    assert_eq!(
        priorities,
        [FilePriority::Normal, FilePriority::Skip, FilePriority::Normal]
    );
    assert_eq!(selection.selected_size(), 23_000);
    assert!(!selection.set(1, FilePriority::High), "padding stays skip");
    assert!(!selection.set(9, FilePriority::High), "no such file");
    assert!(selection.set(0, FilePriority::Skip));
    assert_eq!(selection.selected_size(), 3_000);
    assert!(selection.set(2, FilePriority::Skip));
    assert!(!selection.has_any());
}

#[test]
fn select_only_picks_written_files_by_index() {
    let torrent = hybrid();
    let chosen = SelectedFiles::parse("1-2,40").expect("a selection");
    let selection = Selection::only(&torrent, &chosen);
    let priorities = selection.priorities().to_vec();
    assert_eq!(
        priorities,
        [FilePriority::Skip, FilePriority::Skip, FilePriority::Normal]
    );
    let stored = Selection::from_priorities(
        &torrent,
        vec![FilePriority::Low, FilePriority::High, FilePriority::Low],
    );
    assert_eq!(stored, None, "padding cannot be selected");
    assert_eq!(FilePriority::from_name("high"), Some(FilePriority::High));
}

#[test]
fn the_ratio_divides_by_what_was_downloaded_or_else_by_the_selected_size() {
    let downloaded = SeedProgress {
        uploaded: 1_500,
        downloaded: 1_000,
        selected: 4_000,
        ..Default::default()
    };
    assert_eq!(downloaded.ratio(), Some(Ratio::from_thousandths(1_500)));
    let seeded_from_disk = SeedProgress {
        uploaded: 1_000,
        downloaded: 0,
        selected: 4_000,
        ..Default::default()
    };
    assert_eq!(seeded_from_disk.ratio(), Some(Ratio::from_thousandths(250)));
    assert_eq!(SeedProgress::default().ratio(), None);
}

#[test]
fn seeding_stops_at_the_first_limit_reached() {
    let limits = SeedLimits {
        ratio: Some(Ratio::DEFAULT_LIMIT),
        time: Some(Duration::from_secs(3_600)),
    };
    let mut progress = SeedProgress {
        uploaded: 999,
        downloaded: 1_000,
        selected: 1_000,
        seeding_for: Duration::ZERO,
    };
    assert_eq!(limits.reached(&progress), None);
    progress.uploaded = 1_000;
    assert_eq!(limits.reached(&progress), Some(SeedStop::Ratio));
    progress.uploaded = 0;
    progress.seeding_for = Duration::from_secs(3_600);
    assert_eq!(limits.reached(&progress), Some(SeedStop::Time));
    let unlimited = SeedLimits {
        ratio: None,
        time: None,
    };
    assert_eq!(unlimited.reached(&progress), None);
    assert_eq!(SeedLimits::default().ratio, Some(Ratio::from_thousandths(1_000)));
}

#[test]
fn only_a_stopped_job_no_longer_seeds() {
    assert!(Seeding::Active.is_seeding());
    assert!(Seeding::Metered.is_seeding());
    assert!(
        !Seeding::Stopped {
            reason: SeedStop::Ratio
        }
        .is_seeding()
    );
}

#[test]
fn a_ratio_limit_is_at_most_a_hundred() {
    assert_eq!(Ratio::from_thousandths(u32::MAX), Ratio::MAX);
    assert_eq!(Ratio::from_thousandths(100_001), Ratio::MAX);
    assert_eq!(Ratio::from_thousandths(99_999).thousandths(), 99_999);
}

#[test]
fn stored_priorities_of_another_length_are_refused() {
    let torrent = hybrid();
    let (normal, skip) = (FilePriority::Normal, FilePriority::Skip);
    for priorities in [vec![normal], vec![normal, skip, normal, normal]] {
        let stored = Selection::from_priorities(&torrent, priorities.clone());
        assert_eq!(stored, None, "{priorities:?}");
    }
    assert!(Selection::from_priorities(&torrent, vec![normal, skip, normal]).is_some());
}
