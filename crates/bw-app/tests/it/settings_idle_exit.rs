//! `engine.idle_exit`: 10 minutes unless set, 1 minute to 24 hours, or
//! `never`.

mod support;

use bw_app::AppError;
use bw_core::api::settings::SettingsPatch;
use serde_json::Value;
use support::{Fixture, GatedProtocol, Setup, settings};

async fn engine() -> Fixture {
    let setup = Setup {
        settings: settings(),
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

#[tokio::test(start_paused = true)]
async fn the_grace_is_ten_minutes_unless_set() {
    let fixture = engine().await;

    let json = serde_json::to_value(fixture.engine.settings()).expect("JSON");

    assert_eq!(json["engine.idle_exit"], "10m");
}

fn idle_exit(value: &str) -> SettingsPatch {
    SettingsPatch {
        idle_exit: Some(value.to_owned()),
        ..SettingsPatch::default()
    }
}

#[tokio::test(start_paused = true)]
async fn never_and_a_minute_to_a_day_are_accepted() {
    let fixture = engine().await;

    for value in ["never", "1m", "30m", "24h"] {
        let view = fixture.engine.patch_settings(&idle_exit(value)).await;

        let json = serde_json::to_value(view.expect(value)).expect("JSON");
        assert_eq!(json["engine.idle_exit"], Value::from(value));
    }
}

#[tokio::test(start_paused = true)]
async fn a_grace_under_a_minute_or_over_a_day_is_refused() {
    let fixture = engine().await;

    for value in ["59s", "25h", "soon"] {
        let refused = fixture.engine.patch_settings(&idle_exit(value)).await;

        let Err(AppError::InvalidInput(reason)) = refused else {
            panic!("{value} was not refused: {refused:?}");
        };
        assert!(reason.starts_with("engine.idle_exit "), "{reason}");
    }
}
