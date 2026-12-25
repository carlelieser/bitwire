use crate::locator::Locator;
use crate::request::RequestContext;

use super::{RequestField, RequestRefusal};

/// So no site gets another's secrets.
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

/// So secrets never reach a site they were not given for.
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

fn held(context: &RequestContext) -> impl Iterator<Item = RequestField> {
    context.held_secrets().into_iter().map(RequestField::from)
}
