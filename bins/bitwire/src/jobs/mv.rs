use crate::cli::MvArgs;
use crate::connect::Connect;
use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;

pub async fn run(_: &MvArgs, _: Ctx<'_, impl Connect>) -> Result<Printed, Failure> {
    Err(Failure::new(exit::FAILURE, "not built"))
}
