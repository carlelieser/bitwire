use bw_core::ports::{JobContent, JobPlacement, StatePort, StateWrite};

use super::state::{MAIN, commit, job, queue};

pub async fn run(state: &dyn StatePort) {
    a_private_job_reads_back_private(state).await;
    a_later_write_keeps_a_job_private(state).await;
}

async fn a_private_job_reads_back_private(state: &dyn StatePort) {
    let private = bw_core::ports::JobRecord {
        placement: JobPlacement {
            is_private_download: true,
            ..job(71, MAIN, "private.iso", "https://example.com/private.iso").placement
        },
        ..job(71, MAIN, "private.iso", "https://example.com/private.iso")
    };
    let public = job(72, MAIN, "public.iso", "https://example.com/public.iso");
    let writes = vec![
        StateWrite::PutQueue(queue(MAIN, "Main")),
        StateWrite::put_job(private.clone()),
        StateWrite::put_job(public.clone()),
    ];
    commit(state, writes).await;

    let read = |id| async move { state.job(id).await.expect("job").expect("stored") };
    assert!(
        read(private.id).await.placement.is_private_download,
        "a private job read back ordinary"
    );
    assert!(
        !read(public.id).await.placement.is_private_download,
        "an ordinary job read back private"
    );
    commit(
        state,
        vec![
            StateWrite::DeleteJob(private.id),
            StateWrite::DeleteJob(public.id),
        ],
    )
    .await;
}

async fn a_later_write_keeps_a_job_private(state: &dyn StatePort) {
    let private = bw_core::ports::JobRecord {
        placement: JobPlacement {
            is_private_download: true,
            ..job(73, MAIN, "kept.iso", "https://example.com/kept.iso").placement
        },
        ..job(73, MAIN, "kept.iso", "https://example.com/kept.iso")
    };
    commit(state, vec![StateWrite::put_job(private.clone())]).await;
    let ordinary = bw_core::ports::JobRecord {
        placement: JobPlacement {
            is_private_download: false,
            ..private.clone().placement
        },
        content: JobContent {
            completed_bytes: 9,
            ..private.clone().content
        },
        ..private.clone()
    };

    commit(state, vec![StateWrite::put_job(ordinary)]).await;

    let stored = state.job(private.id).await.expect("job").expect("stored");
    assert_eq!(stored.content.completed_bytes, 9, "the write was stored");
    assert!(
        stored.placement.is_private_download,
        "a write made the private job ordinary"
    );
    commit(state, vec![StateWrite::DeleteJob(private.id)]).await;
}
