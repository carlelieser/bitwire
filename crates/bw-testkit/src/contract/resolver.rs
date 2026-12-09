//! `ResolverPort`: a resolver claims and resolves what it handles, and
//! passes on what it does not with `NotApplicable`.

use bw_core::locator::{Handles, Locator};
use bw_core::ports::{ResolveError, ResolveRequest, ResolverPort};
use bw_core::request::RequestContext;

/// One input the resolver handles and one it does not.
#[derive(Clone, Debug)]
pub struct Fixture {
    pub handled: Locator,
    pub unhandled: Locator,
}

pub async fn run(resolver: &dyn ResolverPort, fixture: &Fixture) {
    claims_only_what_it_handles(resolver, fixture);
    resolves_a_handled_input(resolver, fixture).await;
    declines_an_unhandled_input(resolver, fixture).await;
}

fn request(input: &Locator) -> ResolveRequest {
    ResolveRequest {
        input: input.clone(),
        context: RequestContext::default(),
        probed_mime: None,
        depth: 0,
    }
}

fn claims_only_what_it_handles(resolver: &dyn ResolverPort, fixture: &Fixture) {
    assert_ne!(
        resolver.handles(&fixture.handled),
        Handles::No,
        "resolver does not claim its fixture"
    );
    assert_eq!(
        resolver.handles(&fixture.unhandled),
        Handles::No,
        "resolver claims an input it should not"
    );
}

async fn resolves_a_handled_input(resolver: &dyn ResolverPort, fixture: &Fixture) {
    let resolution = resolver.resolve(request(&fixture.handled)).await;
    let resolution = resolution.unwrap_or_else(|error| panic!("resolve failed: {error}"));
    assert!(!resolution.resources.is_empty(), "resolution has no resources");
}

async fn declines_an_unhandled_input(resolver: &dyn ResolverPort, fixture: &Fixture) {
    let result = resolver.resolve(request(&fixture.unhandled)).await;
    assert!(
        matches!(result, Err(ResolveError::NotApplicable)),
        "unhandled input gave {result:?}, expected NotApplicable"
    );
}
