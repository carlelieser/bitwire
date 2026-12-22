//! What `job.get` shows of a job's request: its method, when it is fetched
//! over HTTP, the response it last got, and its options.

use bw_core::api::request::{RequestMethod, RequestView};
use bw_core::locator::Locator;
use bw_core::request::RequestContext;
use bw_core::response::ProbeResponse;

fn input(link: &str) -> Locator {
    Locator::parse(link).expect("link")
}

fn answer() -> ProbeResponse {
    ProbeResponse::capture(206, [("content-type", &b"text/plain"[..])])
}

#[test]
fn an_http_link_is_fetched_with_get_and_carries_its_response() {
    for link in ["http://example.com/a.bin", "https://example.com/a.bin"] {
        let context = RequestContext {
            user_agent: Some("agent".to_owned()),
            ..RequestContext::default()
        };

        let view = RequestView::of(&input(link), &context, Some(answer()));

        assert_eq!(view.method, Some(RequestMethod::Get), "{link}");
        assert_eq!(view.last_response, Some(answer()), "{link}");
        assert_eq!(view.user_agent.as_deref(), Some("agent"), "{link}");
    }
}

#[test]
fn a_link_that_is_not_http_has_no_method() {
    let view = RequestView::of(
        &input("ftp://example.com/a.bin"),
        &RequestContext::default(),
        None,
    );

    assert_eq!(view.method, None);
    assert_eq!(view.last_response, None);
}

#[test]
fn a_job_not_probed_has_no_response() {
    let view = RequestView::of(
        &input("https://example.com/a.bin"),
        &RequestContext::default(),
        None,
    );

    assert_eq!(view.method, Some(RequestMethod::Get));
    assert_eq!(view.last_response, None);
}
