//! Tokio's paused clock jumps whenever the runtime parks while bytes are
//! still on their way; the speed measured must still be what the caps
//! allow.

use std::time::Duration;

use bw_testkit::server::{Fault, Gate};

use crate::support::capped::{Capped, PATH, RATE};

const CONNECTIONS: u64 = 4;

#[tokio::test(start_paused = true)]
async fn bytes_held_while_tokio_time_jumps_leave_the_measured_speed_exact() {
    let capped = Capped::start(CONNECTIONS as usize).await;
    // The probe takes the first fault and sends its one byte unheld.
    let unused = Gate::new();
    capped.server.inject(
        PATH,
        Fault::Held {
            after: 1,
            gate: unused,
        },
    );
    let gate = Gate::new();
    let held = Fault::Held {
        after: 1_000 * 1_024,
        gate: gate.clone(),
    };
    capped.server.inject(PATH, held);
    let late = tokio::spawn(async move {
        gate.held().await;
        tokio::time::sleep(Duration::from_secs(30 * 24 * 60 * 60)).await;
        gate.open();
    });

    let job = capped.add().await;
    let speed = capped.measure(job).await;

    assert_eq!(speed, CONNECTIONS * RATE);
    late.await.expect("the gate opened");
}
