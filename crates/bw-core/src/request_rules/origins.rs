//! Which origins a job's secrets may reach (ARCHITECTURE §9.2): cookies
//! and headers go to one origin (scheme, host, and port) only; the user
//! agent and referrer go anywhere.

use crate::locator::Locator;
use crate::request::RequestContext;

use super::{RequestField, RequestRefusal};

/// Refuses cookies or headers given once for several inputs when the
/// inputs that take them are on more than one origin (scheme, host, and
/// port), so no site gets another's secrets; cookies are checked first.
/// `takes(index, field)` says whether `inputs[index]` takes the shared
/// `field` rather than its own. A magnet or file is an origin of its own.
pub fn check_one_origin(
    shared: &RequestContext,
    inputs: &[Locator],
    takes: impl Fn(usize, RequestField) -> bool,
) -> Result<(), RequestRefusal> {
    for field in held(shared) {
        let mut origins = inputs
            .iter()
            .enumerate()
            .filter(|(index, _)| takes(*index, field))
            .map(|(_, input)| input.origin());
        let first = origins.next();
        if origins.any(|origin| Some(origin) != first) {
            let reason = format!(
                "the shared {} would reach more than one site; give each input its own",
                field.name()
            );
            return Err(RequestRefusal::new(field, reason));
        }
    }
    Ok(())
}

/// The options `context` holds that only their own origin may receive,
/// in the order a refusal names them. Every field is named here, so one
/// added to the context is sorted into secret or not before it builds.
fn held(context: &RequestContext) -> impl Iterator<Item = RequestField> {
    let RequestContext {
        cookies,
        headers,
        referrer: _,
        user_agent: _,
        credential: _,
        answers: _,
    } = context;
    let secrets = [
        (RequestField::Cookies, cookies.is_some()),
        (RequestField::Headers, !headers.is_empty()),
    ];
    secrets
        .into_iter()
        .filter_map(|(field, is_held)| is_held.then_some(field))
}
