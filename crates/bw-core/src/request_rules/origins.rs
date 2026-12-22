//! Which origins a job's secrets may reach (ARCHITECTURE §9.2): cookies,
//! headers, a credential, and a plugin's answers go to one origin (scheme,
//! host, and port) only; the user agent and referrer go anywhere.

use crate::locator::Locator;
use crate::request::RequestContext;

use super::{RequestField, RequestRefusal};

/// Refuses secrets given once for several inputs when the
/// inputs that take them are on more than one origin (scheme, host, and
/// port), so no site gets another's secrets; they are checked in the
/// order a refusal names them.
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

/// Refuses `input` as a job's new link when it is on another origin than
/// the one the job's secrets are bound to, while the job holds any, so
/// they never reach a site they were not given for. The user agent and
/// referrer may move. The refusal names the first secret held.
pub fn check_moved(context: &RequestContext, input: &Locator) -> Result<(), RequestRefusal> {
    let is_same_origin = context.origin.as_ref() == Some(&input.origin());
    let Some(field) = held(context).next().filter(|_| !is_same_origin) else {
        return Ok(());
    };
    let reason = format!(
        "the secrets saved as the job's {} reach only the site they were given for; clear them before giving a link on another site",
        field.name()
    );
    Err(RequestRefusal::new(field, reason))
}

/// The options `context` holds that only their own origin may receive,
/// in the order a refusal names them.
fn held(context: &RequestContext) -> impl Iterator<Item = RequestField> {
    context.held_secrets().into_iter().map(RequestField::from)
}
