//! `capture.setSiteRule`'s write: one site's rule, removed by `default`.

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol};
use bw_app::AppError;
use bw_core::api::capture::{SiteRule, SiteRuleChoice, SiteRuleView};
use bw_testkit::fakes::MemoryState;

fn rule(site: &str, rule: SiteRule) -> SiteRuleView {
    SiteRuleView {
        site: site.to_owned(),
        rule,
    }
}

#[tokio::test(start_paused = true)]
async fn a_site_rule_is_set_replaced_and_removed() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture
        .engine
        .set_site_rule("example.com", SiteRuleChoice::Always)
        .await
        .expect("set");
    fixture
        .engine
        .set_site_rule("other.org", SiteRuleChoice::Never)
        .await
        .expect("set");
    fixture
        .engine
        .set_site_rule("example.com", SiteRuleChoice::Never)
        .await
        .expect("replaced");

    let rules = fixture.engine.settings().capture.site_rules;

    assert_eq!(
        rules,
        vec![
            rule("example.com", SiteRule::Never),
            rule("other.org", SiteRule::Never)
        ]
    );

    fixture
        .engine
        .set_site_rule("example.com", SiteRuleChoice::Default)
        .await
        .expect("removed");

    let rules = fixture.engine.settings().capture.site_rules;

    assert_eq!(rules, vec![rule("other.org", SiteRule::Never)]);
}

#[tokio::test(start_paused = true)]
async fn a_site_that_holds_no_text_or_too_much_is_refused() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let too_long = "s".repeat(254);

    for site in ["", too_long.as_str()] {
        let refused = fixture.engine.set_site_rule(site, SiteRuleChoice::Always).await;
        assert!(
            matches!(refused, Err(AppError::InvalidInput(_))),
            "{site:?} gave {refused:?}"
        );
    }
    assert!(fixture.engine.settings().capture.site_rules.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_rule_outlives_a_restart() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    fixture
        .engine
        .set_site_rule("example.com", SiteRuleChoice::Always)
        .await
        .expect("set");
    drop(fixture);

    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;

    assert_eq!(
        restarted.engine.settings().capture.site_rules,
        vec![rule("example.com", SiteRule::Always)]
    );
}
