//! A client keeps the first part of what a started engine says on stderr
//! and drains the rest, so an engine that says more never blocks on a full
//! pipe, nor ends on one nobody reads (ARCHITECTURE §12.4). The engine is
//! a stand-in that says about 1 MB on stderr and then ends by itself.
#![cfg(unix)]

use bw_rpc_client::start::{KEPT, Launcher, Parent};
use bw_testkit::executable::write_executable;

/// Says 20,000 lines, each about 50 bytes, and ends with 9 when one is
/// refused.
const CHATTY: &str = "#!/bin/sh\n\
i=0\n\
while [ \"$i\" -lt 20000 ]; do\n\
  printf 'a line no client keeps, number %s\\n' \"$i\" >&2 || exit 9\n\
  i=$((i + 1))\n\
done\n\
exit 0\n";

#[test]
fn an_engine_that_says_more_than_is_kept_is_drained_until_it_ends() {
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("engine.sh");
    write_executable(&program, CHATTY);
    let launcher = Launcher {
        program: &program,
        data: &dir.path().join("data"),
        config: &dir.path().join("config"),
        parent: Parent::App,
    };

    let mut started = launcher.spawn().expect("spawn the stand-in");
    let status = started.wait().expect("wait for the stand-in");
    let said = started.said();

    assert!(status.success(), "the stand-in ended with {status}");
    assert_eq!(said.len(), usize::try_from(KEPT).expect("small"));
}
