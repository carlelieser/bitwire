//! `integrate browser`: register the native-messaging host with each
//! browser found, and repair a registration that is missing or stale.

mod browser;

use crate::cli::{GlobalArgs, IntegrateCommand};
use crate::console::Printed;
use crate::failure::Failure;

pub fn run(command: &IntegrateCommand, global: &GlobalArgs, is_json: bool) -> Result<Printed, Failure> {
    match command {
        IntegrateCommand::Browser => browser::run(global, is_json),
    }
}
