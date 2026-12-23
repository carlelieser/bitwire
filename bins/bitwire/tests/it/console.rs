//! A result that cannot be written, as to a closed pipe, fails the run.

use crate::support;

use std::io::{self, Write};

use bitwire::Console;

/// A stdout whose reader has gone.
struct Closed;

impl Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }
}

#[tokio::test]
async fn a_result_stdout_does_not_take_exits_1_and_says_so() {
    let mut err = Vec::new();
    let code = {
        let mut out = Closed;
        let mut console = Console::new(&mut out, &mut err);
        let args = ["bitwire", "--version"].map(Into::into);
        bitwire::run(args, &mut console, |_| support::Unreachable).await
    };

    assert_eq!(code, 1);
    let said = String::from_utf8(err).expect("UTF-8");
    assert!(
        said.starts_with("error: Bitwire can't write its output: "),
        "{said}"
    );
}
