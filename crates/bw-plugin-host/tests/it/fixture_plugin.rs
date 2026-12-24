//! The fixture plugin, built by a real toolchain (`support::fixture`),
//! under the same guards as the hand-built guests: at debug and release it
//! compiles and starts within the host's instance, memory, resource and
//! stack caps, reaches its imports, and is stopped at its timeout and at
//! its memory limit.

use bw_core::plugin::Capability;
use bw_core::ports::{KvKey, PluginStatePort};
use bw_plugin_host::host::{FaultKind, ResolverInstance};
use bw_plugin_host::logs::Level;

use crate::support::fixture::{Profile, asking, component};
use crate::support::host::{Harness, NOW, id};
use crate::support::timing::{backstop, timed_out};

const STORAGE: &str = "[capabilities]\nstorage = {}";

async fn started(harness: &Harness, profile: Profile) -> ResolverInstance {
    let component = component(profile);
    let started = harness.start(&component, STORAGE, &[Capability::Storage]).await;
    started.unwrap_or_else(|fault| panic!("{profile:?} starts: {fault}"))
}

async fn title(instance: &mut ResolverInstance, case: &str) -> Option<String> {
    let answer = instance.resolve(&asking(case)).await.expect("no fault");
    answer.expect("resolved").title
}

#[tokio::test]
async fn the_fixture_starts_and_reaches_its_imports_at_each_profile() {
    for profile in Profile::ALL {
        let harness = Harness::new();
        let mut instance = started(&harness, profile).await;

        let kv = title(&mut instance, "kv").await;
        let logged = title(&mut instance, "log").await;

        assert_eq!(kv.as_deref(), Some("kv kept"), "{profile:?}");
        assert_eq!(logged.as_deref(), Some("logged"), "{profile:?}");
        let key = KvKey {
            plugin: id(),
            key: "fixture".to_owned(),
        };
        let stored = harness.state.kv_get(&key, NOW).await.expect("read");
        assert_eq!(stored.as_deref(), Some(b"kept".as_slice()), "{profile:?}");
        let lines: Vec<_> = harness
            .log()
            .into_iter()
            .map(|line| (line.level, line.message))
            .collect();
        let expected = [
            (Level::Info, "fixture starts".to_owned()),
            (Level::Info, "fixture resolves".to_owned()),
        ];
        assert_eq!(lines, expected, "{profile:?}");
    }
}

#[tokio::test]
async fn the_fixture_s_loop_stops_at_its_timeout() {
    for profile in Profile::ALL {
        // No fuel yields: only epoch ticks make the loop yield, and a loop
        // that missed one would run out of its fuel instead.
        let harness = Harness::with_config(backstop(20_000_000));
        let mut instance = started(&harness, profile).await;

        let kind = timed_out(&harness, &mut instance, &asking("loop")).await;

        assert_eq!(kind, FaultKind::Timeout, "{profile:?}");
    }
}

#[tokio::test]
async fn the_fixture_allocates_up_to_its_memory_limit_and_faults_past_it() {
    for profile in Profile::ALL {
        let harness = Harness::new();
        let mut within = started(&harness, profile).await;
        let mut past = started(&harness, profile).await;

        let filled = title(&mut within, &format!("alloc:{}", 48 << 20)).await;
        let fault = past
            .resolve(&asking(&format!("alloc:{}", 80 << 20)))
            .await
            .expect_err("past the 64 MiB default");

        assert_eq!(filled.as_deref(), Some("filled 12288 pages"), "{profile:?}");
        assert_eq!(
            fault.kind,
            FaultKind::MemoryLimit,
            "{profile:?}: {}",
            fault.message
        );
    }
}
