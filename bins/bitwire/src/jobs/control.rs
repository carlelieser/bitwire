use crate::cli::JobsArgs;
use crate::connect::Connect;
use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;
use crate::jobs::Verb;
use crate::output::Ctx;

pub async fn run(_: Verb, _: &JobsArgs, _: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    Err(Failure::new(exit::FAILURE, "not built"))
}
