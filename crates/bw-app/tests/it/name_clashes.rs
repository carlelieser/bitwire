//! Names two jobs may not share: ones the volume holds as one, and a job's
//! file against another's part, under every conflict policy (ARCHITECTURE
//! §7.5). The first job waits at the gate, so it holds its name throughout.

use std::sync::Arc;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, folder, settings};
use bw_app::{AddJob, NewJob, Settings};
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, NameFolding};
use bw_testkit::fakes::MemoryStorage;

const POLICIES: [ConflictPolicy; 4] = [
    ConflictPolicy::Rename,
    ConflictPolicy::Overwrite,
    ConflictPolicy::Skip,
    ConflictPolicy::Fail,
];

fn named(name: &str) -> NewJob {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    NewJob {
        name: Some(name.to_owned()),
        ..add.into()
    }
}

async fn on(storage: MemoryStorage, conflict: ConflictPolicy) -> Fixture {
    let setup = Setup {
        storage: Arc::new(storage.with_folder(folder())),
        settings: Settings {
            conflict,
            ..settings()
        },
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::gated_at(BLOCK)).await
}

/// The name a job asking for `names[1]` takes beside one named `names[0]`.
async fn second_beside(storage: MemoryStorage, policy: ConflictPolicy, names: [&str; 2]) -> String {
    let fixture = on(storage, policy).await;
    fixture.engine.add(named(names[0])).await.expect("add");
    fixture.engine.add(named(names[1])).await.expect("add").name
}

#[tokio::test(start_paused = true)]
async fn names_that_differ_only_in_case_clash_where_the_volume_ignores_case() {
    let folding = NameFolding {
        is_case_insensitive: true,
        is_normalization_insensitive: false,
    };
    for policy in POLICIES {
        let storage = MemoryStorage::default().with_name_folding(folding);

        let name = second_beside(storage, policy, ["report.pdf", "Report.pdf"]).await;

        assert_eq!(name, "Report (1).pdf", "under {policy:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn names_that_differ_only_in_case_are_one_name_between_jobs_whatever_the_volume() {
    // Claims fold by the strictest rule (ARCHITECTURE §7.5), so two jobs
    // never write names any volume would hold as one.
    let name = second_beside(
        MemoryStorage::default(),
        ConflictPolicy::Rename,
        ["report.pdf", "Report.pdf"],
    )
    .await;

    assert_eq!(name, "Report (1).pdf");
}

#[tokio::test(start_paused = true)]
async fn no_job_takes_the_name_of_another_jobs_part_nor_its_part_another_jobs_name() {
    for policy in POLICIES {
        let onto_part = ["file.bin", "file.bin.bwpart"];
        let part_onto = ["file.bin.bwpart", "file.bin"];

        let first = second_beside(MemoryStorage::default(), policy, onto_part).await;
        let second = second_beside(MemoryStorage::default(), policy, part_onto).await;

        assert_eq!(first, "file (1).bin.bwpart", "under {policy:?}");
        assert_eq!(second, "file (1).bin", "under {policy:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_file_at_a_names_part_is_never_taken_as_the_jobs_own() {
    for policy in POLICIES {
        let storage = MemoryStorage::default();
        storage.put_file(folder().join("file.bin.bwpart"), b"someone's file");
        let fixture = on(storage, policy).await;

        let job = fixture.engine.add(named("file.bin")).await.expect("add");

        assert_eq!(job.name, "file (1).bin", "under {policy:?}");
    }
}
