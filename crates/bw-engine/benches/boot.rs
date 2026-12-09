//! Engine cold start on a fresh data folder: lock, create and migrate the
//! database, write the token, and listen.

use std::time::Instant;

use bw_engine::{Engine, EngineConfig};
use bw_testkit::bench;

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime");
    bench::per_run("engine/cold_start", || {
        let dir = tempfile::tempdir().expect("temp dir");
        let config = EngineConfig::for_data_dir(dir.path().join("data"));
        let started = Instant::now();
        let engine = runtime.block_on(Engine::start(config)).expect("start");
        let elapsed = started.elapsed();
        runtime.block_on(engine.shutdown());
        elapsed
    });
}
