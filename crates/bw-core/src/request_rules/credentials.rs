use percent_encoding::percent_decode_str;
use url::Url;

use super::values::check_length;
use super::{RequestField, RequestRefusal};
use crate::locator::Locator;
use crate::request::{Credentials, Login, RequestContext, Secret};

const FIELD: RequestField = RequestField::Credentials;

/// Basic sends a user name in UTF-8 (RFC 7617) and Digest as `username*`
/// (RFC 7616), so any script is allowed.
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

pub(super) fn length(credentials: &Credentials) -> usize {
    match &credentials.login {
        Login::Password { user_name, password } => user_name.expose().len() + password.expose().len(),
        Login::Bearer(token) => token.expose().len(),
    }
}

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

pub fn take_login(input: Locator) -> Result<(Locator, Option<Credentials>), RequestRefusal> {
    let Locator::Url(url) = &input else {
        return Ok((input, None));
    };
    let user_name = decoded(url.username());
    let password = decoded(url.password().unwrap_or(""));
    let can_send_unencrypted = url.scheme() == "http";
    let credentials = (!user_name.expose().is_empty()).then(|| Credentials {
        login: Login::Password { user_name, password },
        can_send_unencrypted,
    });
    if let Some(given) = &credentials {
        check(given).map_err(|refusal| refusal.at("input"))?;
    }
    Ok((input.without_login(), credentials))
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
