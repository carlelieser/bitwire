use std::path::PathBuf;

use bw_core::api::MAX_FRAME_LEN;
use bw_core::api::job::JobView;
use bw_core::api::listing::{MAX_LISTED_BYTES, encoded_len};
use bw_core::bounded::{Label, Message, OriginText};
use bw_core::category::FolderKept;
use bw_core::checksum::{
    Algorithm, Checksum, ChecksumOrigin, ChecksumScope, MAX_ALGORITHM_NAME_BYTES, MAX_CHECKSUM_TEXT_BYTES,
    MAX_CHECKSUMS, MAX_DIGEST_BYTES, with_added, with_found, with_pieces,
};
use bw_core::filename::MAX_NAME_BYTES;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{
    AuthChallenge, AuthScheme, DiskFull, JobContent, JobErrors, JobPlacement, JobRecord, JobSource,
    RecordedFailure,
};
use bw_core::text_bounds::{
    MAX_DIRECTORY_BYTES, MAX_INPUT_BYTES, MAX_LABEL_BYTES, MAX_MESSAGE_BYTES, MAX_VIEW_BYTES,
};
use serde_json::{Value, json};

use crate::support::records::record;

fn control(len: usize) -> String {
    "\u{1}".repeat(len)
}

fn root() -> PathBuf {
    PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" })
}

fn failed() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    })
}

fn wire(job: &JobRecord) -> Value {
    serde_json::to_value(JobView::new(job, |_| true)).expect("a view")
}

#[test]
fn each_text_past_its_bound_is_cut_to_it_and_named() {
    let link = format!("https://example.com/?{}", "q".repeat(2 * MAX_INPUT_BYTES));
    let job = JobRecord {
        source: JobSource {
            input: Locator::parse(&link).expect("a URL"),
            ..record(failed()).source
        },
        placement: JobPlacement {
            directory: Some(root().join("d".repeat(2 * MAX_DIRECTORY_BYTES))),
            ..record(failed()).placement
        },
        errors: JobErrors {
            failure: Some(RecordedFailure::said(Message::cut(
                "m".repeat(2 * MAX_MESSAGE_BYTES),
            ))),
            ..record(failed()).errors
        },
        content: JobContent {
            mime: Some(Label::cut("t".repeat(2 * MAX_LABEL_BYTES))),
            ..record(failed()).content
        },
        ..record(failed())
    };

    let view = wire(&job);

    assert_eq!(view["cut"], json!(["errorMessage", "input", "directory", "mime"]));
    assert_eq!(view["input"].as_str().map(str::len), Some(MAX_INPUT_BYTES));
    assert_eq!(
        view["directory"].as_str().map(str::len),
        Some(MAX_DIRECTORY_BYTES)
    );
    assert_eq!(
        view["error"]["message"].as_str().map(str::len),
        Some(MAX_MESSAGE_BYTES)
    );
    assert_eq!(view["mime"].as_str().map(str::len), Some(MAX_LABEL_BYTES));
    assert!(link.starts_with(view["input"].as_str().expect("the link")));
}

#[test]
fn a_full_volumes_long_name_is_cut_and_named() {
    let paused = State::Paused {
        reason: PauseReason::DiskFull,
        resume_step: None,
    };
    let job = JobRecord {
        errors: JobErrors {
            disk_full: Some(DiskFull::on(Label::cut("v".repeat(MAX_LABEL_BYTES + 1)), None)),
            ..record(paused).errors
        },
        ..record(paused)
    };

    let view = wire(&job);

    assert_eq!(view["cut"], json!(["diskFullVolume"]));
    assert_eq!(
        view["diskFull"]["volume"].as_str().map(str::len),
        Some(MAX_LABEL_BYTES)
    );
}

#[test]
fn a_text_cut_inside_a_character_keeps_the_whole_characters_before_it() {
    let job = JobRecord {
        content: JobContent {
            mime: Some(Label::cut(format!("{}é", "t".repeat(MAX_LABEL_BYTES - 1)))),
            ..record(failed()).content
        },
        ..record(failed())
    };

    let view = wire(&job);

    assert_eq!(view["mime"], json!("t".repeat(MAX_LABEL_BYTES - 1)));
    assert_eq!(view["cut"], json!(["mime"]));
}

#[test]
fn a_view_within_every_bound_names_nothing_cut() {
    assert!(wire(&record(failed())).get("cut").is_none());
}

fn largest() -> JobRecord {
    let mut job = JobRecord {
        source: JobSource {
            input: Locator::from_path(&root().join(control(MAX_INPUT_BYTES - root().as_os_str().len())))
                .expect("a path"),
            name: control(MAX_NAME_BYTES),
            ..record(failed()).source
        },
        placement: JobPlacement {
            directory: Some(root().join(control(MAX_DIRECTORY_BYTES - root().as_os_str().len()))),
            ..record(failed()).placement
        },
        errors: JobErrors {
            failure: Some(RecordedFailure {
                challenge: Some(AuthChallenge {
                    origin: OriginText::cut(format!("https://{}.example", "h".repeat(240))),
                    schemes: vec![AuthScheme::Basic, AuthScheme::Digest, AuthScheme::Bearer],
                    realm: Some("\u{10ffff}".repeat(AuthChallenge::MAX_REALM_CHARS)),
                }),
                ..RecordedFailure::said(Message::cut(control(MAX_MESSAGE_BYTES)))
            }),
            ..record(failed()).errors
        },
        content: JobContent {
            mime: Some(Label::cut(control(MAX_LABEL_BYTES))),
            ..record(failed()).content
        },
        ..record(failed())
    };
    job.content.checksums = (0..MAX_CHECKSUMS).map(plugin_checksum).collect();
    job
}

#[test]
fn the_largest_view_fits_a_listing_three_times_and_a_message_twelve_times() {
    let view = JobView::new(&largest(), |_| true);

    assert!(view.cut.is_empty());
    assert!(
        encoded_len(&view) <= MAX_VIEW_BYTES,
        "{} bytes",
        encoded_len(&view)
    );
}

// The bound a view is held to leaves a listing room for three, a message
// for twelve, and a checksum as people write it is short.
const _: () = assert!(3 * MAX_VIEW_BYTES <= MAX_LISTED_BYTES);
const _: () = assert!(12 * MAX_VIEW_BYTES <= MAX_FRAME_LEN);
const _: () = assert!(MAX_CHECKSUM_TEXT_BYTES < 200);

fn plugin_checksum(index: usize) -> Checksum {
    let hex = "ab".repeat(MAX_DIGEST_BYTES);
    Checksum::whole_file(
        Algorithm::Other(format!("h{index}")),
        &hex,
        ChecksumOrigin::Header,
    )
    .expect("a checksum")
}

#[test]
fn a_job_keeps_at_most_its_bound_of_checksums_the_ones_it_had_first() {
    let had: Vec<_> = (0..MAX_CHECKSUMS - 1).map(plugin_checksum).collect();
    let found: Vec<_> = (100..103).map(plugin_checksum).collect();

    let added = with_added(&had, &found);
    let replaced = with_found(
        &[],
        &(0..2 * MAX_CHECKSUMS).map(plugin_checksum).collect::<Vec<_>>(),
        ChecksumOrigin::Header,
    );

    assert_eq!(added.len(), MAX_CHECKSUMS);
    assert_eq!(added[..had.len()], had[..]);
    assert_eq!(added[had.len()], found[0]);
    assert_eq!(replaced.len(), MAX_CHECKSUMS);
}

fn piece_checksum(start: u64) -> Checksum {
    Checksum {
        scope: ChecksumScope::Range(start..start + 1),
        ..plugin_checksum(0)
    }
}

#[test]
fn pieces_keep_a_jobs_whole_file_checksums_and_stop_at_the_bound() {
    let whole: Vec<_> = (0..MAX_CHECKSUMS - 2).map(plugin_checksum).collect();
    let pieces: Vec<_> = (0..40).map(piece_checksum).collect();

    let kept = with_pieces(&whole, pieces.clone());
    let again = with_pieces(&kept, vec![piece_checksum(1)]);

    assert_eq!(kept.len(), MAX_CHECKSUMS);
    assert_eq!(kept[..whole.len()], whole[..]);
    assert_eq!(kept[whole.len()..], pieces[..2]);
    // A piece found again takes the place of the one it repeats.
    assert_eq!(again.len(), MAX_CHECKSUMS);
    assert_eq!(again.last(), Some(&piece_checksum(1)));
}

#[test]
fn a_digest_or_name_past_its_bound_is_no_checksum() {
    let longest = "ab".repeat(MAX_DIGEST_BYTES);
    let longer = "ab".repeat(MAX_DIGEST_BYTES + 1);
    let long_name = Algorithm::Other("x".repeat(MAX_ALGORITHM_NAME_BYTES + 1));
    let name = Algorithm::Other("x".repeat(MAX_ALGORITHM_NAME_BYTES));

    assert!(Checksum::whole_file(name.clone(), &longest, ChecksumOrigin::User).is_ok());
    assert!(Checksum::whole_file(name, &longer, ChecksumOrigin::User).is_err());
    assert!(Checksum::whole_file(long_name, &longest, ChecksumOrigin::User).is_err());
}

#[test]
fn whole_file_checksums_found_after_pieces_fill_a_job_are_all_kept() {
    let pieces: Vec<_> = (0..MAX_CHECKSUMS as u64).map(piece_checksum).collect();
    let found = [plugin_checksum(1), plugin_checksum(2)];
    let before_the_bound: Vec<_> = pieces.iter().cloned().chain(found.clone()).collect();

    let kept = [
        with_found(&pieces, &found, ChecksumOrigin::Header),
        with_added(&pieces, &found),
        with_pieces(&before_the_bound, vec![piece_checksum(100)]),
    ];

    for checksums in kept {
        assert_eq!(checksums.len(), MAX_CHECKSUMS);
        assert_eq!(checksums[..found.len()], found[..]);
    }
}

#[test]
fn a_job_sorting_left_in_its_folder_says_so_in_its_view() {
    let job = JobRecord {
        placement: JobPlacement {
            folder_kept: Some(FolderKept::too_long("documents")),
            ..record(failed()).placement
        },
        ..record(failed())
    };

    let view = wire(&job);

    assert_eq!(
        view["folderKept"],
        json!({ "reason": "tooLong", "category": "documents" })
    );
    assert!(wire(&record(failed())).get("folderKept").is_none());
}
