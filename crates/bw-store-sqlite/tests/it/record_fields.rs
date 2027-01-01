//! Decoding builds on a queued record, so a forgotten column reads as the
//! queued value: every field but the queued record's own three is set to
//! something else here, and a field added later must be set too.

use std::path::PathBuf;
use std::time::Duration;

use bw_core::bounded::{Label, Message, OriginText};
use bw_core::category::FolderKept;
use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::ports::{
    AuthChallenge, AuthScheme, DiskFull, FailureDetail, JobRecord, RecordedFailure, StatePort, StateWrite,
};
use bw_core::time::Timestamp;
use bw_core::torrent::{Ratio, SeedLimit, SeedStop, Seeding, SwarmOptions};
use bw_store_sqlite::SqliteStore;

use crate::support::filled;

const QUEUE: QueueId = QueueId::from_parts(1, 1);

fn failed(job: &mut JobRecord) {
    job.status.state = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    job.errors.failure = Some(RecordedFailure {
        message: Message::cut("request to example.com failed: reset"),
        detail: Some(FailureDetail::CredentialsUnavailable),
        challenge: Some(AuthChallenge {
            origin: OriginText::cut("https://files.example.com"),
            schemes: vec![AuthScheme::Basic, AuthScheme::Digest],
            realm: Some("Files".to_owned()),
        }),
        retry_kind: None,
        http_status: None,
    });
    job.errors.disk_full = Some(DiskFull {
        volume: Some(Label::cut("Backup")),
        needed_bytes: Some(1 << 40),
        is_data_folder: false,
    });
    job.scheduling.retry_at = Some(Timestamp(1_700_000_030));
}

fn progressed(job: &mut JobRecord) {
    job.source.name = "every.iso".to_owned();
    job.placement.directory = Some(PathBuf::from("/downloads/isos"));
    job.content.total_bytes = Some(4_096);
    job.content.completed_bytes = 1_024;
    job.content.mime = Some(Label::cut("application/x-iso9660-image"));
    job.content.has_ranges = Some(true);
    job.status.created_at = Timestamp(1_700_000_000);
    job.status.completed_at = Some(Timestamp(1_700_000_900));
    job.retention.completion = Some(7);
    job.retention.ages_from = Some(Timestamp(1_700_000_800));
    job.retention.ageing_at = Some(Timestamp(1_700_000_700));
    job.status.started_at = Some(Timestamp(1_700_000_500));
    job.status.elapsed_seconds = 75;
    job.scheduling.position = -3;
    job.source.context_revision = 3;
    job.content.mismatch_restarts = 1;
    job.content.checksums = vec![Checksum::from_text(&"ab".repeat(32), ChecksumOrigin::User).expect("SHA-256")];
}

fn chosen(job: &mut JobRecord) {
    job.limits.max_connections = Some(32);
    job.limits.download_limit = Some(64_000);
    job.content.ignores_content_digest = true;
    job.content.has_seen_content_digest = true;
    job.placement.category = "my-isos".to_owned();
    job.placement.is_category_chosen = true;
    job.placement.is_folder_by_category = true;
    job.placement.folder_kept = Some(FolderKept::too_long("documents"));
    job.placement.is_file_replaced = true;
    job.placement.is_private_download = true;
    job.placement.conflict = ConflictPolicy::Overwrite.into();
    job.torrent.seeding = Some(Seeding::Stopped {
        reason: SeedStop::Ratio,
    });
    job.torrent.swarm = SwarmOptions {
        seed_ratio: SeedLimit::At(Ratio::from_thousandths(2_000)),
        seed_time: SeedLimit::At(Duration::from_secs(60)),
        upload_limit: Some(32_000),
        is_sequential: true,
    };
}

fn full() -> JobRecord {
    let input = Locator::parse("https://example.com/every.iso").expect("URL");
    let mut job = JobRecord::queued(JobId::from_parts(1, 1), QUEUE, input);
    failed(&mut job);
    progressed(&mut job);
    chosen(&mut job);
    job
}

fn fields(job: &JobRecord) -> Vec<(String, String)> {
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in format!("{job:#?}").lines().skip(1) {
        // A nested value's lines, and its closing bracket, go with the field
        // before. Sub-struct fields sit one level deeper and count too;
        // deeper still is a value's own fields.
        let name = line.strip_prefix("        ").or_else(|| line.strip_prefix("    "));
        let is_field = name.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_lowercase()));
        match (is_field, fields.last_mut()) {
            (true, _) => {
                let (name, value) = line.trim().split_once(':').expect("a field");
                let is_container = ["JobSource", "JobStatus", "JobScheduling", "JobRetention", "JobErrors", "JobContent", "JobPlacement", "JobLimits", "JobTorrent"]
                    .iter()
                    .any(|ty| value.trim_end().ends_with(&format!("{ty} {{")));
                if is_container {
                    // A sub-struct's opening; its fields follow on their own lines.
                } else {
                    fields.push((name.to_owned(), value.to_owned()));
                }
            }
            (false, Some((_, value))) => value.push_str(line),
            (false, None) => {}
        }
    }
    fields
}

#[test]
fn the_record_sets_every_field_but_the_queued_records_own() {
    let full = full();
    let queued = JobRecord::queued(full.id, full.queue, full.source.input.clone());

    let (set, unset) = (fields(&full), fields(&queued));

    assert_eq!(set.len(), unset.len());
    let same: Vec<&str> = set
        .iter()
        .zip(&unset)
        .filter(|(set, unset)| set == unset)
        .map(|(set, _)| set.0.as_str())
        .collect();
    assert_eq!(same, ["id", "queue", "input"]);
}

#[tokio::test]
async fn every_field_reads_back_after_a_reopen() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("bitwire.db");
    let record = full();
    let store = SqliteStore::open(&path).expect("open");
    filled(&store, &[QUEUE], std::slice::from_ref(&record)).await;
    let checksums = StateWrite::PutChecksums {
        job: record.id,
        checksums: record.content.checksums.clone(),
    };
    store.commit(vec![checksums]).await.expect("checksums");
    drop(store);

    let store = SqliteStore::open(&path).expect("reopen");

    assert_eq!(store.job(record.id).await.expect("read"), Some(record));
}
