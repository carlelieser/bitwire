//! Fakes of the login items' files, registry values, and service.

mod files;
mod service;
mod values;

use std::path::PathBuf;

use bw_integrate::login_item::{App, Names};
pub use files::MemoryFiles;
pub use service::FakeService;
pub use values::{MemoryValues, Stored};

/// The release build's names.
pub fn names() -> Names {
    Names::of("Bitwire", false)
}

pub fn app(program: &str) -> App {
    App {
        names: names(),
        program: Ok(PathBuf::from(program)),
    }
}
