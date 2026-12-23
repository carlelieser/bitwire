//! Every secret a request context holds is bound to its origin
//! (ARCHITECTURE §9.2): credentials or a plugin's answers alone keep a
//! job's link on its site, reach no other, and are dropped as cookies and
//! headers are.

use bw_core::locator::Locator;
use bw_core::request::{Credentials, Login, RequestContext, Secret};
use bw_core::request_rules::{RequestField, check_moved};
use url::Url;

const SITE: &str = "https://files.example.com/file.bin";
const OTHER_SITE: &str = "https://other.example.net/file.bin";
const SECRET: &str = "hunter2";

fn locator(input: &str) -> Locator {
    Locator::parse(input).expect("locator")
}

/// Contexts that each hold one kind of secret alone, bound to `SITE`, with
/// the field a refusal names for it.
fn each_secret_alone() -> [(RequestContext, RequestField); 2] {
    let credential = RequestContext {
        credentials: Some(Credentials {
            login: Login::Bearer(Secret::new(SECRET)),
            can_send_unencrypted: false,
        }),
        ..RequestContext::default()
    };
    let answers = RequestContext {
        answers: vec![("password".to_owned(), Secret::new(SECRET))],
        ..RequestContext::default()
    };
    [
        (credential.bound_to(&locator(SITE)), RequestField::Credentials),
        (answers.bound_to(&locator(SITE)), RequestField::Answers),
    ]
}

#[test]
fn credentials_or_answers_alone_keep_the_link_on_its_site() {
    for (context, field) in each_secret_alone() {
        let refusal = check_moved(&context, &locator(OTHER_SITE)).expect_err("refused");

        assert_eq!((refusal.field, refusal.path.as_str()), (field, field.name()));
        assert!(!refusal.reason.contains(SECRET), "{}", refusal.reason);
        assert_eq!(check_moved(&context, &locator(SITE)), Ok(()), "{field:?}");
    }
}

#[test]
fn credentials_or_answers_alone_reach_no_other_site() {
    let other = Url::parse(OTHER_SITE).expect("url");
    for (context, field) in each_secret_alone() {
        assert!(context.holds_secrets(), "{field:?}");
        assert!(!context.is_bound_to(&other), "{field:?}");
        assert!(context.is_bound_to(&Url::parse(SITE).expect("url")), "{field:?}");
        assert!(!context.without_secrets().holds_secrets(), "{field:?}");
    }
}
