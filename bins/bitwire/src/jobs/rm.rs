use crate::cli::RmArgs;
use crate::connect::Connect;
use crate::console::{Console, Printed};
use crate::exit;
use crate::failure::Failure;
use crate::output::Ctx;

pub async fn run(_: &RmArgs, _: Ctx<'_, impl Connect>, _: &mut Console<'_>) -> Result<Printed, Failure> {
    Err(Failure::new(exit::FAILURE, "not built"))
}
