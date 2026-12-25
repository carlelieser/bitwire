//! The item's state and refusals as the window reads them.

use bw_integrate::login_item::{LoginItemError, LoginItemState, Operation};
use serde_json::{json, to_value};

#[test]
fn states_and_refusals_are_typed_for_the_window() {
    let failed = LoginItemError::Failed {
        operation: Operation::FindProgram,
        reason: "no /proc".to_owned(),
    };

    assert_eq!(
        to_value(LoginItemState::NeedsApproval).ok(),
        Some(json!("needsApproval"))
    );
    assert_eq!(to_value(LoginItemState::Off).ok(), Some(json!("off")));
    assert_eq!(
        to_value(LoginItemError::AppImageUnknown).ok(),
        Some(json!({ "kind": "appImageUnknown" }))
    );
    assert_eq!(
        to_value(LoginItemError::KeptOff).ok(),
        Some(json!({ "kind": "keptOff" }))
    );
    assert_eq!(
        to_value(failed).ok(),
        Some(json!({ "kind": "failed", "operation": "findProgram", "reason": "no /proc" }))
    );
}
