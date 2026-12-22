//! A job never keeps a category that is gone (FEATURES F-3.3): it is
//! handed back to the rules, and only a change that drops a category
//! looks for such jobs.

mod support;

use bw_app::AddJob;
use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::locator::Locator;
use support::{Fixture, GatedProtocol, idle};

const UBUNTU: &str = "https://example.com/ubuntu.iso";

fn isos() -> CategorySetting {
    CategorySetting {
        id: "isos".to_owned(),
        name: "ISOs".to_owned(),
        extensions: vec!["iso".to_owned()],
        folder: None,
    }
}

fn user(categories: Vec<CategorySetting>) -> SettingsPatch {
    SettingsPatch {
        categories_user: Some(categories),
        ..SettingsPatch::default()
    }
}

fn ubuntu() -> AddJob {
    AddJob {
        input: Locator::parse(UBUNTU).expect("URL"),
        directory: None,
        queue: None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_change_that_drops_no_category_reads_no_jobs() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture.engine.add(ubuntu()).await.expect("add");
    let limit = SettingsPatch {
        download_limit: Some(Some("5MB".to_owned())),
        ..SettingsPatch::default()
    };
    idle().await;
    let before = fixture.state.job_list_reads();

    fixture.engine.patch_settings(&limit).await.expect("patch");
    fixture.engine.patch_settings(&user(vec![isos()])).await.expect("patch");

    assert_eq!(fixture.state.job_list_reads(), before);
}
