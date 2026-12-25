//! The one mapping from what ended a command to its exit status
//! (ARCHITECTURE §10.2), row by row, including the rows no command
//! reaches yet.

use bitwire::exit::{self, Ended};

#[test]
fn each_way_a_command_ends_has_its_status() {
    let rows = [
        (Ended::Refused, 2),
        (Ended::Unreachable, 3),
        (Ended::ChecksumMismatch, 4),
        (Ended::Interrupted, 130),
        (Ended::Other, 1),
    ];

    for (ended, status) in rows {
        assert_eq!(exit::status(ended), status, "{ended:?}");
    }
}
