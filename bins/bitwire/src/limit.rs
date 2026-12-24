use crate::cli::LimitArgs;
use crate::connect::Connect;
use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;

pub async fn run(_: &LimitArgs, _: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    Err(Failure::new(exit::FAILURE, "not built"))
}
