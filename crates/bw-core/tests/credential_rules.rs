//! Where a job's credentials may go and what a link's own login becomes
//! (FEATURES F-2.6).

use bw_core::locator::Locator;
use bw_core::request::{Credentials, Login, Secret};
use bw_core::request_rules::{may_send_to, take_login};
use url::Url;

fn url(text: &str) -> Url {
    Url::parse(text).expect("a URL")
}

fn credentials(can_send_unencrypted: bool) -> Credentials {
    Credentials {
        login: Login::Password {
            user_name: Secret::new("ann"),
            password: Secret::new("s3cret"),
        },
        can_send_unencrypted,
    }
}

fn link_login(link: &str) -> Credentials {
    let (_, login) = take_login(Locator::Url(url(link))).expect("a login the job can send");
    login.expect("the link's login")
}

#[test]
fn a_link_login_may_cross_unencrypted_only_when_the_link_is_http() {
    assert!(link_login("http://ann:s3cret@example.com/a").can_send_unencrypted);
    assert!(!link_login("https://ann:s3cret@example.com/a").can_send_unencrypted);
}

#[test]
fn an_https_link_login_never_goes_to_http_on_its_host() {
    let login = link_login("https://ann:s3cret@example.com/a");

    assert!(!may_send_to(
        &login,
        &url("https://example.com/a"),
        &url("http://example.com/a")
    ));
}

#[test]
fn http_credentials_follow_an_upgrade_to_https_on_the_same_host() {
    let bound = url("http://example.com/a");

    for hop in ["https://example.com/b", "https://example.com:443/b"] {
        assert!(may_send_to(&credentials(true), &bound, &url(hop)), "{hop}");
    }
    assert!(may_send_to(
        &credentials(true),
        &url("http://example.com:80/a"),
        &url("https://example.com/b")
    ));
}

#[test]
fn an_upgrade_to_another_host_carries_no_credentials() {
    let bound = url("http://example.com/a");

    for hop in ["https://files.example.com/a", "https://example.org/a"] {
        assert!(!may_send_to(&credentials(true), &bound, &url(hop)), "{hop}");
    }
}

#[test]
fn an_upgrade_off_the_default_ports_carries_no_credentials() {
    let cases = [
        ("http://example.com:8080/a", "https://example.com/a"),
        ("http://example.com:8080/a", "https://example.com:8443/a"),
        ("http://example.com/a", "https://example.com:8443/a"),
    ];
    for (bound, hop) in cases {
        assert!(
            !may_send_to(&credentials(true), &url(bound), &url(hop)),
            "{bound} to {hop}"
        );
    }
}

#[test]
fn credentials_go_to_their_own_origin_over_http_only_when_allowed() {
    let bound = url("http://example.com/a");

    assert!(may_send_to(
        &credentials(true),
        &bound,
        &url("http://example.com/b")
    ));
    assert!(!may_send_to(
        &credentials(false),
        &bound,
        &url("http://example.com/b")
    ));
    assert!(!may_send_to(
        &credentials(true),
        &url("https://example.com/a"),
        &url("http://example.com/a")
    ));
}

#[test]
fn a_user_name_may_be_in_any_script() {
    let context = bw_core::request::RequestContext {
        credentials: Some(Credentials {
            login: Login::Password {
                user_name: Secret::new("Zoë 名前"),
                password: Secret::new("s3cret"),
            },
            can_send_unencrypted: false,
        }),
        ..Default::default()
    };

    assert_eq!(bw_core::request_rules::check(&context), Ok(()));
}

#[test]
fn a_link_login_the_job_cannot_send_is_refused_at_the_link() {
    let link = Locator::Url(url("https://ann%3Ax:s3cret@example.com/a"));

    let refusal = take_login(link).expect_err("a colon in the user name");

    assert_eq!(refusal.path, "input");
    assert_eq!(refusal.field, bw_core::request_rules::RequestField::Credentials);
}
