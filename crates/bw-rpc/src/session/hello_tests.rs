//! Which grants a token's matches give, including the case `rotate` never
//! makes: a token equal to both.

use super::hello::{CAPTURE, SESSION, matched};

#[test]
fn a_token_equal_to_both_is_granted_as_the_capture_token() {
    assert_eq!(matched(true, true), Some(&CAPTURE));
    assert_eq!(matched(false, true), Some(&SESSION));
    assert_eq!(matched(false, false), None);
}
