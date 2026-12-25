//! A result that cannot be written, as to a closed pipe, fails the run; a
//! console asks only when stdin and stderr are both terminals.

use crate::support;

use std::io::{self, Write};

use bitwire::{Console, Terminals};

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

#[test]
fn a_console_can_ask_only_when_stdin_and_stderr_are_terminals() {
    let cases = [
        ((true, true), true),
        ((true, false), false),
        ((false, true), false),
        ((false, false), false),
    ];

    for ((is_stdin, is_stderr), can_ask) in cases {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut answers = io::Cursor::new(Vec::new());
        let terminals = Terminals { is_stdin, is_stderr };
        let console = Console::new(&mut out, &mut err).asking(terminals, &mut answers);

        assert_eq!(console.can_ask(), can_ask, "{terminals:?}");
    }
}
