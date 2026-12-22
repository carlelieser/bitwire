//! What a job's credentials may hold, where they may go, and the ones a
//! link carries as its user name and password.

use percent_encoding::percent_decode_str;
use url::Url;

use super::values::check_length;
use super::{RequestField, RequestRefusal};
use crate::locator::Locator;
use crate::request::{Credentials, Login, RequestContext, Secret};

const FIELD: RequestField = RequestField::Credentials;

/// Refuses an empty user name or one Basic cannot carry, a user name or
/// password with control characters, and a bearer token outside `token68`
/// (RFC 9110 §11.2), each by its path under `credentials`. A user name
/// may be in any script: Basic sends it in UTF-8 (RFC 7617), Digest as
/// `username*` (RFC 7616 §3.4.4).
pub(super) fn check(credentials: &Credentials) -> Result<(), RequestRefusal> {
    match &credentials.login {
        Login::Password { user_name, password } => {
            check_user_name(user_name.expose()).map_err(|refusal| refusal.at("credentials.userName"))?;
            check_password(password.expose()).map_err(|refusal| refusal.at("credentials.password"))
        }
        Login::Bearer(token) => {
            check_token(token.expose()).map_err(|refusal| refusal.at("credentials.token"))
        }
    }
}

/// The bytes the credentials hold, toward the options' total.
pub(super) fn length(credentials: &Credentials) -> usize {
    match &credentials.login {
        Login::Password { user_name, password } => user_name.expose().len() + password.expose().len(),
        Login::Bearer(token) => token.expose().len(),
    }
}

/// Refuses credentials bound for an `http` input unless the person allowed
/// them to cross the network unencrypted.
pub fn check_sent_to(context: &RequestContext, input: &Locator) -> Result<(), RequestRefusal> {
    let Some(credentials) = &context.credentials else {
        return Ok(());
    };
    let is_plain_http = matches!(input, Locator::Url(url) if url.scheme() == "http");
    if !is_plain_http || credentials.can_send_unencrypted {
        return Ok(());
    }
    Err(RequestRefusal::new(
        FIELD,
        "the link is http, so the credentials would cross the network unencrypted; set allowUnencrypted to send them anyway",
    ))
}

/// Whether credentials bound to the link `bound` may go to `hop`: its own
/// origin, over `http` only when they may cross unencrypted; or, from an
/// `http` link, the same host upgraded to `https`, both on their scheme's
/// default port. No other origin gets them.
pub fn may_send_to(credentials: &Credentials, bound: &Url, hop: &Url) -> bool {
    if hop.origin() == bound.origin() {
        return hop.scheme() == "https" || credentials.can_send_unencrypted;
    }
    is_upgrade(bound, hop)
}

fn is_upgrade(bound: &Url, hop: &Url) -> bool {
    let is_secured = bound.scheme() == "http" && hop.scheme() == "https";
    let is_default_port = bound.port().is_none() && hop.port().is_none();
    is_secured && is_default_port && bound.host() == hop.host()
}

/// `input` without the user name and password its URL holds, and those as
/// credentials, which may go over `http` only when the link itself is
/// `http`. A password without a user name is dropped with it. Credentials
/// the job could not send are refused at `input`, the link that holds them.
pub fn take_login(input: Locator) -> Result<(Locator, Option<Credentials>), RequestRefusal> {
    let Locator::Url(mut url) = input else {
        return Ok((input, None));
    };
    let user_name = decoded(url.username());
    let password = decoded(url.password().unwrap_or(""));
    let has_login = !url.username().is_empty() || url.password().is_some();
    if has_login {
        url.set_username("").expect("a URL with a user name can drop it");
        url.set_password(None)
            .expect("a URL with a user name can drop the password");
    }
    let can_send_unencrypted = url.scheme() == "http";
    let credentials = (!user_name.expose().is_empty()).then(|| Credentials {
        login: Login::Password { user_name, password },
        can_send_unencrypted,
    });
    if let Some(given) = &credentials {
        check(given).map_err(|refusal| refusal.at("input"))?;
    }
    Ok((Locator::Url(url), credentials))
}

fn decoded(text: &str) -> Secret {
    Secret::new(percent_decode_str(text).decode_utf8_lossy())
}

fn check_user_name(user_name: &str) -> Result<(), RequestRefusal> {
    if user_name.trim().is_empty() {
        return Err(RequestRefusal::new(FIELD, "the user name must not be empty"));
    }
    check_text("the user name", user_name)?;
    if user_name.contains(':') {
        return Err(RequestRefusal::new(FIELD, "the user name must not hold a colon"));
    }
    Ok(())
}

fn check_password(password: &str) -> Result<(), RequestRefusal> {
    check_text("the password", password)
}

/// Refuses text past the length bound or holding control characters.
fn check_text(what: &str, text: &str) -> Result<(), RequestRefusal> {
    check_length(FIELD, what, text)?;
    if text.chars().any(char::is_control) {
        return Err(RequestRefusal::new(
            FIELD,
            format!("{what} must not hold control characters"),
        ));
    }
    Ok(())
}

fn check_token(token: &str) -> Result<(), RequestRefusal> {
    check_length(FIELD, "the token", token)?;
    let body = token.trim_end_matches('=');
    let is_token68 = !body.is_empty() && body.bytes().all(is_token68);
    if is_token68 {
        return Ok(());
    }
    Err(RequestRefusal::new(
        FIELD,
        "the token may hold only letters, digits, and -._~+/, then any = signs",
    ))
}

fn is_token68(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~+/".contains(&byte)
}
